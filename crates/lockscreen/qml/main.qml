// The lock screen. All words and numbers come from the Rust Clock object;
// this file only lays them out and handles the swipe.
import QtQuick
import QtQuick.Window
import org.phoneos.lockscreen

Window {
    id: root
    visible: true
    visibility: Window.FullScreen
    title: "phoneos-lockscreen"
    color: "#101418"
    LayoutMirroring.enabled: clock.rtl
    LayoutMirroring.childrenInherit: true

    Clock {
        id: clock
    }

    // Background (also in screenshots, which only capture the content).
    Rectangle {
        anchors.fill: parent
        color: root.color
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: clock.refresh()
    }

    // Screenshot tests: draw once, save a picture, quit.
    Timer {
        interval: 500
        running: clock.snapshot !== ""
        onTriggered: root.contentItem.grabToImage(function (result) {
            result.saveToFile(clock.snapshot);
            console.log("phoneos-lockscreen: saved " + clock.snapshot);
            Qt.quit();
        })
    }

    // The PIN typed so far (never shown, only counted as dots).
    property string pin: ""
    property bool padShown: clock.start_on_pad

    function submit() {
        if (pin.length === 0)
            return;
        if (clock.check_pin(pin)) {
            console.log("phoneos-lockscreen: unlocked");
            Qt.quit();
            return;
        }
        pin = "";
        shake.restart();
    }
    function press(d) {
        if (pin.length < 32)
            pin += d;
        idle.restart();
    }

    // Keyboard: digits, Backspace, Enter (also how the tests type).
    Item {
        id: keys
        anchors.fill: parent
        focus: true
        Keys.onPressed: function (event) {
            if (event.text.length === 1 && "0123456789٠١٢٣٤٥٦٧٨٩".indexOf(event.text) >= 0) {
                root.padShown = true;
                root.press(event.text);
            } else if (event.key === Qt.Key_Backspace) {
                root.pin = root.pin.slice(0, -1);
            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                root.submit();
            } else if (event.key === Qt.Key_Escape) {
                root.pin = "";
                root.padShown = false;
            } else {
                return;
            }
            event.accepted = true;
        }
    }

    // Back to the clock after 30 s without a key.
    Timer {
        id: idle
        interval: 30000
        running: root.padShown && clock.snapshot === ""
        onTriggered: {
            root.pin = "";
            root.padShown = false;
        }
    }

    // The clock face: moves up with the finger; let go past a third of the
    // height to show the PIN pad, otherwise it slides back.
    Item {
        id: face
        width: root.width
        height: root.height
        visible: !root.padShown
        y: Math.min(0, drag)
        opacity: 1 + y / (root.height * 0.6)
        property real drag: 0

        Behavior on y {
            enabled: !swipe.active
            NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
        }

        Text {
            id: time
            anchors.horizontalCenter: parent.horizontalCenter
            y: parent.height * 0.22
            text: clock.time
            color: "white"
            font.pixelSize: Math.round(root.height * 0.16)
            font.weight: Font.Light
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: time.bottom
            anchors.topMargin: 8
            text: clock.date
            color: "#c8d0d8"
            font.pixelSize: Math.round(root.height * 0.035)
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: root.height * 0.08
            text: clock.hint
            color: "#8a96a3"
            font.pixelSize: Math.round(root.height * 0.025)
        }
    }

    DragHandler {
        id: swipe
        enabled: !root.padShown
        target: null
        yAxis.enabled: true
        xAxis.enabled: false
        onTranslationChanged: face.drag = translation.y
        onActiveChanged: {
            if (active)
                return;
            if (face.drag < -root.height / 3) {
                console.log("phoneos-lockscreen: PIN pad");
                root.padShown = true;
                idle.restart();
            }
            face.drag = 0;
        }
    }

    // The PIN pad.
    Item {
        id: pad
        anchors.fill: parent
        visible: root.padShown
        property real key: Math.min(root.width / 5, root.height / 8)

        Column {
            anchors.centerIn: parent
            spacing: pad.key * 0.2

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: clock.prompt
                color: "white"
                font.pixelSize: Math.round(pad.key * 0.32)
            }
            // One dot per digit typed.
            Item {
                anchors.horizontalCenter: parent.horizontalCenter
                width: pad.key * 3
                height: pad.key * 0.25
                Row {
                    id: dots
                    anchors.verticalCenter: parent.verticalCenter
                    x: (parent.width - width) / 2
                    spacing: pad.key * 0.15
                    transform: Translate { id: shift }
                    Repeater {
                        model: root.pin.length
                        Rectangle {
                            width: pad.key * 0.18
                            height: width
                            radius: width / 2
                            color: "white"
                        }
                    }
                }
                SequentialAnimation {
                    id: shake
                    loops: 2
                    NumberAnimation { target: shift; property: "x"; to: 12; duration: 50 }
                    NumberAnimation { target: shift; property: "x"; to: -12; duration: 100 }
                    NumberAnimation { target: shift; property: "x"; to: 0; duration: 50 }
                }
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                height: pad.key * 0.35
                text: clock.message
                color: "#ff8a80"
                font.pixelSize: Math.round(pad.key * 0.24)
            }

            // Phone keypads keep 1 2 3 left to right in every language.
            Grid {
                anchors.horizontalCenter: parent.horizontalCenter
                columns: 3
                spacing: pad.key * 0.25
                LayoutMirroring.enabled: false
                LayoutMirroring.childrenInherit: true

                Repeater {
                    model: [1, 2, 3, 4, 5, 6, 7, 8, 9, -1, 0, -2]
                    Rectangle {
                        width: pad.key * 1.1
                        height: pad.key * 0.8
                        radius: height / 2
                        color: tap.pressed ? "#3a4652" : "#222a32"
                        Text {
                            anchors.centerIn: parent
                            text: modelData >= 0 ? clock.digit(modelData) : (modelData === -1 ? "\u232B" : "\u2713")
                            color: "white"
                            font.pixelSize: Math.round(pad.key * 0.38)
                        }
                        TapHandler {
                            id: tap
                            onTapped: {
                                if (modelData >= 0)
                                    root.press(String(modelData));
                                else if (modelData === -1)
                                    root.pin = root.pin.slice(0, -1);
                                else
                                    root.submit();
                            }
                        }
                    }
                }
            }
        }
    }
}
