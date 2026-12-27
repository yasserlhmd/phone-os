// The notifications and quick settings panel. All words and the list come
// from the Rust Panel object; this file only lays them out.
// Text from apps is always shown as plain text (never as HTML).
import QtQuick
import QtQuick.Window
import org.phoneos.notifications

Window {
    id: root
    visible: true
    visibility: Window.FullScreen
    title: "phoneos-notification-panel"
    color: "#0d1117"
    LayoutMirroring.enabled: panel.rtl
    LayoutMirroring.childrenInherit: true

    Panel {
        id: panel
    }

    property var items: JSON.parse(panel.items)

    // Say where each quick-settings tile is when the panel comes on screen,
    // so tests (and later, accessibility tools) can find them.
    function reportTiles() {
        var tiles = [wifiTile, dataTile, airplaneTile, dndTile];
        for (var i = 0; i < tiles.length; i++) {
            var t = tiles[i];
            if (!t.visible)
                continue;
            var c = t.mapToItem(root.contentItem, t.width / 2, t.height / 2);
            panel.report_tile(t.objectName, Math.round(c.x), Math.round(c.y));
        }
    }
    onActiveChanged: if (active) reportTiles()
    readonly property real unit: Math.max(8, Math.min(width, height) / 40)

    Rectangle {
        anchors.fill: parent
        color: root.color
    }

    Timer {
        interval: 500
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            // On screen (the shell makes us active): what we list is seen.
            // (Not in screenshot tests, which show both windows at once.)
            if (root.active && panel.snapshot === "")
                panel.mark_seen();
            else
                panel.refresh();
        }
    }

    // Screenshot tests: draw once, save pictures of the panel and the
    // pop-up ("<name>-popup.png"), quit.
    Timer {
        interval: 800
        running: panel.snapshot !== ""
        onTriggered: popupWindow.contentItem.grabToImage(function (pop) {
            var popFile = panel.snapshot.replace(/\.png$/, "") + "-popup.png";
            pop.saveToFile(popFile);
            console.log("phoneos-notification-panel: saved " + popFile);
            root.contentItem.grabToImage(function (result) {
                result.saveToFile(panel.snapshot);
                console.log("phoneos-notification-panel: saved " + panel.snapshot);
                Qt.quit();
            });
        })
    }

    // The pop-up banner for a new notification: a second, small window
    // that the shell shows over apps under the status bar. It opens while
    // there is something new and closes by itself after a few seconds.
    // Tapping it opens the panel (the shell does that).
    Window {
        id: popupWindow
        visible: panel.popup_shown
        title: "phoneos-notification-popup"
        flags: Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus
        width: Math.max(root.unit * 20, root.width - root.unit * 2)
        height: popupContent.height + root.unit * 2.4
        color: "transparent"
        LayoutMirroring.enabled: panel.rtl
        LayoutMirroring.childrenInherit: true

        Rectangle {
            anchors.fill: parent
            radius: root.unit
            color: panel.popup_critical ? "#3d1d1d" : "#161b22"
            border.color: panel.popup_critical ? "#f85149" : "#4f8cff"
            border.width: 1

            Column {
                id: popupContent
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: root.unit * 1.2
                spacing: root.unit * 0.4

                Text {
                    width: parent.width
                    text: panel.popup_app
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    horizontalAlignment: Text.AlignLeft
                    color: "#8b949e"
                    font.pixelSize: root.unit * 1.3
                }
                Text {
                    width: parent.width
                    text: panel.popup_summary
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    horizontalAlignment: Text.AlignLeft
                    color: "#f0f6fc"
                    font.pixelSize: root.unit * 1.7
                    font.bold: true
                }
                Text {
                    width: parent.width
                    visible: text !== ""
                    text: panel.popup_body
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    horizontalAlignment: Text.AlignLeft
                    color: "#c9d1d9"
                    font.pixelSize: root.unit * 1.5
                }
            }
        }
    }

    Column {
        id: header
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: root.unit * 2
        spacing: root.unit * 1.5

        // Quick settings: a tile per switch, then the brightness slider.
        // A tile is hidden when the phone has nothing behind it (no Wi-Fi,
        // no modem, no backlight on the virtual phone).
        Flow {
            width: parent.width
            spacing: root.unit

            QuickTile {
                id: wifiTile
                objectName: "wifiTile"
                visible: panel.has_wifi
                label: panel.wifi_label
                on: panel.wifi_on
                onToggled: panel.set_wifi(!panel.wifi_on)
            }
            QuickTile {
                id: dataTile
                objectName: "dataTile"
                visible: panel.has_data
                label: panel.data_label
                on: panel.data_on
                onToggled: panel.set_mobile_data(!panel.data_on)
            }
            QuickTile {
                id: airplaneTile
                objectName: "airplaneTile"
                visible: panel.has_wifi || panel.has_data
                label: panel.airplane_label
                on: panel.airplane_on
                onToggled: panel.set_airplane(!panel.airplane_on)
            }
            QuickTile {
                id: dndTile
                objectName: "dndTile"
                label: panel.dnd_label
                on: panel.dnd
                onToggled: panel.set_do_not_disturb(!panel.dnd)
            }
        }

        // Brightness: drag or tap along the bar. Fills from the start side
        // (the right in Arabic).
        Item {
            id: brightnessRow
            visible: panel.brightness >= 0
            width: parent.width
            height: root.unit * 5
            Text {
                id: brightnessName
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                text: panel.brightness_label
                textFormat: Text.PlainText
                color: "#c9d1d9"
                font.pixelSize: root.unit * 1.6
            }
            Rectangle {
                id: track
                anchors.left: brightnessName.right
                anchors.leftMargin: root.unit * 1.5
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                height: root.unit * 1.2
                radius: height / 2
                color: "#21262d"
                Rectangle {
                    anchors.left: parent.left
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    width: parent.width * Math.max(0, panel.brightness) / 100
                    radius: parent.radius
                    color: "#4f8cff"
                }
                MouseArea {
                    anchors.fill: parent
                    anchors.margins: -root.unit * 1.5
                    function pick(mx) {
                        var f = Math.min(1, Math.max(0, (mx - root.unit * 1.5) / track.width));
                        if (panel.rtl)
                            f = 1 - f;
                        panel.change_brightness(Math.round(f * 100));
                    }
                    onPressed: mouse => pick(mouse.x)
                    onPositionChanged: mouse => pick(mouse.x)
                }
            }
        }

        Item {
            width: parent.width
            height: root.unit * 4
            Text {
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                text: panel.title
                textFormat: Text.PlainText
                color: "#f0f6fc"
                font.pixelSize: root.unit * 2.4
                font.bold: true
            }
            Text {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                visible: root.items.length > 0
                text: panel.clear_label
                textFormat: Text.PlainText
                color: "#4f8cff"
                font.pixelSize: root.unit * 1.6
                MouseArea {
                    anchors.fill: parent
                    anchors.margins: -root.unit
                    onClicked: panel.clear_all()
                }
            }
        }
    }

    Text {
        anchors.centerIn: parent
        visible: root.items.length === 0
        text: panel.empty_label
        textFormat: Text.PlainText
        color: "#8b949e"
        font.pixelSize: root.unit * 1.8
    }

    ListView {
        id: list
        anchors.top: header.bottom
        anchors.topMargin: root.unit
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: root.unit * 2
        anchors.rightMargin: root.unit * 2
        spacing: root.unit
        clip: true
        model: root.items

        delegate: Item {
            id: row
            required property var modelData
            width: list.width
            height: card.height

            Rectangle {
                id: card
                width: parent.width
                height: content.height + root.unit * 2.4
                radius: root.unit
                color: row.modelData.critical ? "#3d1d1d" : "#161b22"
                border.color: row.modelData.critical ? "#f85149" : "#30363d"
                border.width: 1

                Column {
                    id: content
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: root.unit * 1.2
                    spacing: root.unit * 0.4

                    Item {
                        width: parent.width
                        height: appText.height
                        Text {
                            id: appText
                            anchors.left: parent.left
                            text: row.modelData.app
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            width: parent.width - ageText.width - root.unit
                            color: "#8b949e"
                            font.pixelSize: root.unit * 1.3
                        }
                        Text {
                            id: ageText
                            anchors.right: parent.right
                            text: row.modelData.age
                            textFormat: Text.PlainText
                            color: "#8b949e"
                            font.pixelSize: root.unit * 1.3
                        }
                    }
                    Text {
                        width: parent.width
                        text: row.modelData.summary
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        horizontalAlignment: Text.AlignLeft
                        color: "#f0f6fc"
                        font.pixelSize: root.unit * 1.7
                        font.bold: true
                    }
                    Text {
                        width: parent.width
                        visible: text !== ""
                        text: row.modelData.body
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        maximumLineCount: 4
                        elide: Text.ElideRight
                        horizontalAlignment: Text.AlignLeft
                        color: "#c9d1d9"
                        font.pixelSize: root.unit * 1.5
                    }
                }

                // Swipe sideways to dismiss.
                DragHandler {
                    id: drag
                    yAxis.enabled: false
                    onActiveChanged: {
                        if (!active) {
                            if (Math.abs(card.x) > card.width / 3)
                                panel.dismiss(row.modelData.id);
                            else
                                card.x = 0;
                        }
                    }
                }
                opacity: 1 - Math.min(0.7, Math.abs(x) / width)
            }
        }
    }
}
