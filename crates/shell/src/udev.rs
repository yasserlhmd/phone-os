//! Real-screen mode: draw straight to the graphics card (DRM/KMS), read
//! touch, keys and mouse through libinput, and get device access through
//! libseat (so we run as a normal user, without root).
//!
//! This is what runs on a phone or on the virtual phone. The winit mode in
//! `winit.rs` is only for trying the shell inside a desktop window.
//!
//! Scope for now: one graphics card, the first connected screen, its preferred
//! mode. Hot-plugging screens and multiple screens come later (desktop mode).

use std::time::Duration;

use smithay::{
    backend::{
        allocator::{
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
            Fourcc,
        },
        drm::{
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
            DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, NodeType,
        },
        egl::{EGLContext, EGLDisplay},
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{element::surface::WaylandSurfaceRenderElement, gles::GlesRenderer},
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::primary_gpu,
    },
    desktop::space::{space_render_elements, SpaceRenderElements},
    output::{Mode as OutputMode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            EventLoop, LoopHandle,
        },
        drm::control::{connector, Device as ControlDevice, ModeTypeFlags},
        input::Libinput,
        rustix::fs::OFlags,
    },
    utils::DeviceFd,
};

use crate::{bars::BarElement, CalloopData, ShellState};

type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;
type Out = DrmOutput<Allocator, Exporter, (), DrmDeviceFd>;
type Elem = ShellElement;

smithay::backend::renderer::element::render_elements! {
    /// What one frame is made of: our bars on top, then apps.
    pub ShellElement<=GlesRenderer>;
    Bar=BarElement<GlesRenderer>,
    Space=SpaceRenderElements<GlesRenderer, WaylandSurfaceRenderElement<GlesRenderer>>,
    Lock=WaylandSurfaceRenderElement<GlesRenderer>,
}

/// Background colour behind apps (dark grey, same as the winit mode).
const CLEAR: [f32; 4] = [0.1, 0.1, 0.1, 1.0];

/// Everything the real-screen mode keeps alive.
pub struct UdevData {
    session: LibSeatSession,
    // Kept so the card stays configured; also needed to pause and resume.
    manager: DrmOutputManager<Allocator, Exporter, (), DrmDeviceFd>,
    drm_output: Out,
    renderer: GlesRenderer,
    output: Output,
    handle: LoopHandle<'static, CalloopData>,
}

/// Start the real-screen mode. Fails with a plain message when there is no
/// seat (for example when started over SSH without a logind/seatd session) or
/// no connected screen.
pub fn init_udev(
    event_loop: &mut EventLoop<'static, CalloopData>,
    data: &mut CalloopData,
) -> Result<(), Box<dyn std::error::Error>> {
    // Let libseat explain itself in our log (which seat backend it picked,
    // and why it waits or fails).
    libseat::set_log_level(libseat::LogLevel::Debug);
    tracing::info!("opening a seat session");
    let (mut session, session_notifier) =
        LibSeatSession::new().map_err(|e| format!("could not open a seat session: {e}"))?;
    let seat_name = session.seat();
    tracing::info!(seat = %seat_name, active = session.is_active(), "seat session opened");

    // Which graphics card to use: PHONEOS_DRM_DEVICE wins, else the seat's
    // primary card, else the first card we find.
    let path = match std::env::var_os("PHONEOS_DRM_DEVICE") {
        Some(p) => std::path::PathBuf::from(p),
        None => primary_gpu(&seat_name)?
            .or_else(|| {
                smithay::backend::udev::all_gpus(&seat_name)
                    .ok()
                    .and_then(|v| v.into_iter().next())
            })
            .ok_or("no graphics card found")?,
    };
    tracing::info!(?path, "using graphics card");

    let fd = session.open(
        &path,
        OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
    )?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, drm_notifier) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd)?;

    tracing::info!("graphics card opened; starting OpenGL ES");
    let mut renderer = make_renderer(&gbm)?;
    let render_node = DrmNode::from_file(drm.device_fd())
        .ok()
        .and_then(|n| n.node_with_type(NodeType::Render).and_then(Result::ok));

    // Pick the first connected screen, its preferred mode and a display
    // controller (CRTC) that can drive it.
    let resources = drm.resource_handles()?;
    let conn = resources
        .connectors()
        .iter()
        .filter_map(|h| drm.get_connector(*h, false).ok())
        .find(|c| c.state() == connector::State::Connected)
        .ok_or("no connected screen found")?;
    let mode = conn
        .modes()
        .iter()
        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| conn.modes().first())
        .copied()
        .ok_or("screen reports no modes")?;
    let crtc = conn
        .encoders()
        .iter()
        .filter_map(|e| drm.get_encoder(*e).ok())
        .flat_map(|enc| resources.filter_crtcs(enc.possible_crtcs()))
        .next()
        .ok_or("no display controller for the screen")?;
    let planes = drm.planes(&crtc).ok();

    let (w_mm, h_mm) = conn.size().unwrap_or((0, 0));
    let output = Output::new(
        format!("{:?}-{}", conn.interface(), conn.interface_id()),
        PhysicalProperties {
            size: (w_mm as i32, h_mm as i32).into(),
            subpixel: Subpixel::Unknown,
            make: "phone-os".into(),
            model: "screen".into(),
        },
    );
    let out_mode = OutputMode::from(mode);
    let _global = output.create_global::<ShellState>(&data.display_handle);
    output.change_current_state(Some(out_mode), None, None, Some((0, 0).into()));
    output.set_preferred(out_mode);
    data.state.space.map_output(&output, (0, 0));
    data.state.popup_space.map_output(&output, (0, 0));

    let allocator = GbmAllocator::new(
        gbm.clone(),
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );
    let exporter = GbmFramebufferExporter::new(gbm.clone(), render_node);
    let render_formats = renderer
        .egl_context()
        .dmabuf_render_formats()
        .iter()
        .copied()
        .collect::<smithay::backend::allocator::format::FormatSet>();
    // Offer apps GPU buffers (linux-dmabuf) in the formats we can draw, and
    // tell them which graphics card to use. Without this GTK apps fall back
    // to drawing in software, which is slow.
    // Except on the virtual phone: its graphics card (virtio-gpu) is drawn by
    // software on the host, and GTK's GPU drawing there took minutes to show
    // a window where software drawing took 20 s. PHONEOS_GPU_BUFFERS=1/0
    // overrides the choice.
    let driver = smithay::reexports::drm::Device::get_driver(&drm)
        .map(|d| d.name().to_string_lossy().into_owned())
        .unwrap_or_default();
    let offer = match std::env::var("PHONEOS_GPU_BUFFERS").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => driver != "virtio_gpu",
    };
    let main_node = render_node.or_else(|| DrmNode::from_file(drm.device_fd()).ok());
    let feedback = main_node.filter(|_| offer).map(|node| {
        smithay::wayland::dmabuf::DmabufFeedbackBuilder::new(
            node.dev_id(),
            render_formats.iter().copied(),
        )
        .build()
    });
    match feedback {
        Some(Ok(feedback)) => {
            let global = data
                .state
                .dmabuf_state
                .create_global_with_default_feedback::<ShellState>(&data.display_handle, &feedback);
            data.state.dmabuf_global = Some(global);
            tracing::info!(
                formats = render_formats.iter().count(),
                "offering GPU buffers to apps"
            );
        }
        Some(Err(e)) => tracing::warn!("could not offer GPU buffers to apps: {e}"),
        None if !offer => {
            tracing::info!(%driver, "not offering GPU buffers to apps on this graphics card")
        }
        None => tracing::warn!("could not offer GPU buffers to apps: no device node"),
    }
    let mut manager = DrmOutputManager::new(
        drm,
        allocator,
        exporter,
        Some(gbm),
        [Fourcc::Abgr8888, Fourcc::Argb8888],
        render_formats,
    );
    let drm_output = manager
        .initialize_output::<_, Elem>(
            crtc,
            mode,
            &[conn.handle()],
            &output,
            planes,
            &mut renderer,
            &DrmOutputRenderElements::default(),
        )
        .map_err(|e| format!("could not set up the screen: {e}"))?;

    tracing::info!(?mode, "screen set up");
    // Touch, keys and mouse.
    let mut libinput =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    libinput
        .udev_assign_seat(&seat_name)
        .map_err(|()| "could not attach input devices to the seat")?;
    let input_backend = LibinputInputBackend::new(libinput.clone());

    let handle = event_loop.handle();
    handle.insert_source(input_backend, |event, _, data| {
        if let InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. } = event {
            return;
        }
        data.state.process_input_event(event);
    })?;

    handle.insert_source(drm_notifier, |event, _, data| match event {
        DrmEvent::VBlank(_crtc) => {
            if let Some(udev) = data.udev.as_mut() {
                if let Err(e) = udev.drm_output.frame_submitted() {
                    tracing::warn!("frame submit failed: {e}");
                }
            }
            render(data);
        }
        DrmEvent::Error(e) => tracing::error!("graphics card error: {e}"),
    })?;

    handle.insert_source(session_notifier, move |event, _, data| {
        let Some(udev) = data.udev.as_mut() else {
            return;
        };
        match event {
            SessionEvent::PauseSession => {
                tracing::info!("session paused (switched away)");
                libinput.suspend();
                udev.manager.pause();
            }
            SessionEvent::ActivateSession => {
                tracing::info!("session resumed");
                if libinput.resume().is_err() {
                    tracing::warn!("could not resume input devices");
                }
                if let Err(e) = udev.manager.activate(false) {
                    tracing::warn!("could not resume the screen: {e}");
                }
                render(data);
            }
        }
    })?;

    data.udev = Some(UdevData {
        session,
        manager,
        drm_output,
        renderer,
        output,
        handle: handle.clone(),
    });
    std::env::set_var("WAYLAND_DISPLAY", &data.state.socket_name);
    std::env::set_var("XDG_CURRENT_DESKTOP", "phoneos");
    share_session_env();

    // Draw the first frame; after that, each finished frame (VBlank) asks
    // for the next one.
    render(data);
    Ok(())
}

/// Create the OpenGL ES renderer on the card.
#[allow(unsafe_code)]
fn make_renderer(gbm: &GbmDevice<DrmDeviceFd>) -> Result<GlesRenderer, Box<dyn std::error::Error>> {
    // SAFETY: the GBM device stays alive (cloned into the allocator and the
    // output manager) for as long as the EGL display that uses it.
    let display = unsafe { EGLDisplay::new(gbm.clone())? };
    let context = EGLContext::new(&display)?;
    // SAFETY: the context was just created on this thread and is only used
    // through this renderer.
    let renderer = unsafe { GlesRenderer::new(context)? };
    Ok(renderer)
}

/// Draw one frame and hand it to the card. When nothing changed, try again
/// a little later so animations and new windows still show up.
fn render(data: &mut CalloopData) {
    let Some(udev) = data.udev.as_mut() else {
        return;
    };
    if !udev.session.is_active() {
        return;
    }
    let state = &mut data.state;

    let Some(mode) = udev.output.current_mode() else {
        return;
    };
    // A lock screen on ext-session-lock: only its surface is drawn.
    let lock_surface = if state.lock.is_locked() {
        state.live_lock_surface().map(|s| s.wl_surface().clone())
    } else {
        None
    };
    if let Some(surface) = lock_surface {
        let elements: Vec<Elem> =
            smithay::backend::renderer::element::surface::render_elements_from_surface_tree(
                &mut udev.renderer,
                &surface,
                (0, 0),
                1.0,
                1.0,
                smithay::backend::renderer::element::Kind::Unspecified,
            )
            .into_iter()
            .map(ShellElement::Lock)
            .collect();
        let mut queued = false;
        match udev.drm_output.render_frame(
            &mut udev.renderer,
            &elements,
            CLEAR,
            smithay::backend::drm::compositor::FrameFlags::DEFAULT,
        ) {
            Ok(result) if !result.is_empty => match udev.drm_output.queue_frame(()) {
                Ok(()) => queued = true,
                Err(e) => tracing::warn!("could not queue frame: {e}"),
            },
            Ok(_) => {}
            Err(e) => tracing::warn!("render failed: {e}"),
        }
        let output = udev.output.clone();
        smithay::desktop::utils::send_frames_surface_tree(
            &surface,
            &output,
            state.start_time.elapsed(),
            Some(Duration::ZERO),
            |_, _| Some(output.clone()),
        );
        let _ = data.display_handle.flush_clients();
        if !queued {
            let timer = Timer::from_duration(Duration::from_millis(16));
            let _ = udev.handle.insert_source(timer, |_, _, data| {
                render(data);
                TimeoutAction::Drop
            });
        }
        return;
    }
    // Front to back: a notification pop-up, our bars (and the home
    // screen), then apps.
    let mut elements: Vec<Elem> =
        match space_render_elements(&mut udev.renderer, [&state.popup_space], &udev.output, 1.0) {
            Ok(e) => e.into_iter().map(ShellElement::Space).collect(),
            Err(_) => Vec::new(),
        };
    elements.extend(
        state
            .bars
            .elements(&mut udev.renderer, mode.size.w, mode.size.h)
            .into_iter()
            .map(ShellElement::Bar),
    );
    if state.own_home() {
        let home = state
            .home
            .elements(&mut udev.renderer, mode.size.w, mode.size.h);
        elements.extend(home.into_iter().map(ShellElement::Bar));
    }
    match space_render_elements(&mut udev.renderer, [&state.space], &udev.output, 1.0) {
        Ok(e) => elements.extend(e.into_iter().map(ShellElement::Space)),
        Err(e) => {
            tracing::warn!("no screen mode: {e:?}");
            return;
        }
    }

    let mut queued = false;
    match udev.drm_output.render_frame(
        &mut udev.renderer,
        &elements,
        CLEAR,
        smithay::backend::drm::compositor::FrameFlags::DEFAULT,
    ) {
        Ok(result) if !result.is_empty => match udev.drm_output.queue_frame(()) {
            Ok(()) => queued = true,
            Err(e) => tracing::warn!("could not queue frame: {e}"),
        },
        Ok(_) => {}
        Err(e) => tracing::warn!("render failed: {e}"),
    }

    let output = udev.output.clone();
    let handle = udev.handle.clone();
    state
        .space
        .elements()
        .chain(state.popup_space.elements())
        .for_each(|window| {
            window.send_frame(
                &output,
                state.start_time.elapsed(),
                Some(Duration::ZERO),
                |_, _| Some(output.clone()),
            )
        });
    state.space.refresh();
    state.popup_space.refresh();
    state.popups.cleanup();
    let _ = data.display_handle.flush_clients();

    if !queued {
        // No VBlank will come, so wake ourselves in about one frame.
        let timer = Timer::from_duration(Duration::from_millis(16));
        let _ = handle.insert_source(timer, |_, _, data| {
            render(data);
            TimeoutAction::Drop
        });
    }
}

/// Tell D-Bus and the user's service manager where our screen is, so apps
/// they start for us (D-Bus activated apps such as Calculator) open on our
/// screen instead of looking for the previous one.
fn share_session_env() {
    let res = std::process::Command::new("dbus-update-activation-environment")
        .args([
            "--systemd",
            "WAYLAND_DISPLAY",
            "XDG_SESSION_TYPE",
            "XDG_CURRENT_DESKTOP",
        ])
        .status();
    match res {
        Ok(s) if s.success() => tracing::info!("shared WAYLAND_DISPLAY with D-Bus and systemd"),
        Ok(s) => tracing::warn!("dbus-update-activation-environment failed: {s}"),
        Err(e) => tracing::warn!("could not run dbus-update-activation-environment: {e}"),
    }
}
