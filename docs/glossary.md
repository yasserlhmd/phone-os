# Glossary

Plain meanings of the words used in this project.

| Word | Meaning |
|---|---|
| **A/B slots** | Two copies of the system on the phone. Updates go into the copy you are not using; if the new one fails, the phone goes back to the old one |
| **APKBUILD** | A recipe file that tells Nura's tools how to build one package |
| **Bootloader** | The small program that starts the phone and picks which system to load. "Unlocking" it lets you install your own system |
| **CI (continuous integration)** | Robots on GitHub that build and test every change automatically |
| **Component** | A package that fills a role, such as a keyboard |
| **Compositor** | The program that draws all windows on the screen and passes touches to the right app |
| **Crate** | A Rust package. Our code is split into several small crates |
| **CXX-Qt** | A bridge that lets our Rust code drive screens written in QML |
| **D-Bus / Varlink** | Ways for programs on the phone to talk to each other |
| **Fastboot** | A mode on Android-style phones, and a computer tool, for writing system images over USB |
| **Halium** | A way to run Linux on top of Android's hardware drivers. Our fallback if mainline lacks a feature (like VoLTE calls) |
| **IMS** | The phone-network system that carries VoLTE calls and SMS over 4G |
| **Kernel** | The core of the operating system that talks to the hardware |
| **Mainline** | The official Linux kernel, rather than a phone maker's old modified copy |
| **Manifest** | A small file where a component says what it is and what roles it fills |
| **microG** | A free replacement for Google's background services, so some Android apps work without Google |
| **musl** | The small system library Nura (and Alpine Linux) uses; we check our code builds against it |
| **Nura** | The Linux phone system formerly called postmarketOS. We start from its SHIFTphone 8 and Fairphone 5 support |
| **pmaports / pmbootstrap** | Nura's package recipes / Nura's build tool |
| **QEMU / virtual phone** | A program that pretends to be a phone on a normal computer |
| **QML** | A language for describing screens (buttons, lists, animations), used with Qt |
| **qbootctl** | The tool that switches A/B slots on Qualcomm phones |
| **RFC** | "Request for comments": a short design proposal written before building something others depend on |
| **Role** | A slot in the system that one component fills at a time, such as keyboard or lock screen |
| **RTL** | Right-to-left, how Arabic is written. The whole interface mirrors for it |
| **Rust** | The main programming language we use. It prevents many crashes and security holes |
| **Smithay** | A Rust toolkit for building compositors |
| **VoLTE** | Voice calls over 4G. Needed in Kuwait because 3G is switched off |
| **Waydroid** | Runs Android apps in a container on Linux |
