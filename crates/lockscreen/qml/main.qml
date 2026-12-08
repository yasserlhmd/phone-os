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

    // Everything moves up with the finger; let go past a third of the
    // height to unlock, otherwise it slides back.
    Item {
        id: face
        width: root.width
        height: root.height
        y: Math.min(0, drag.translation)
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
        target: null
        yAxis.enabled: true
        xAxis.enabled: false
        onTranslationChanged: face.drag = translation.y
        onActiveChanged: {
            if (active)
                return;
            if (face.drag < -root.height / 3) {
                console.log("phoneos-lockscreen: unlocked");
                Qt.quit();
            } else {
                face.drag = 0;
            }
        }
    }
}
