// The on-screen keyboard. The keys and what they do come from the Rust
// Keys object; this file only lays them out. Rows read right to left in
// Arabic.
import QtQuick
import QtQuick.Window
import org.phoneos.keyboard

Window {
    id: root
    visible: true
    width: 720
    height: 300
    title: "phoneos-keyboard"
    color: "#161b22"
    flags: Qt.WindowDoesNotAcceptFocus

    Keys {
        id: keys
    }

    property var rows: JSON.parse(keys.rows)
    readonly property real gap: Math.max(3, width / 160)
    readonly property real keyHeight: (height - gap * (rows.length + 1)) / Math.max(1, rows.length)

    // Screenshot tests: draw once, save a picture, quit.
    Timer {
        interval: 800
        running: keys.snapshot !== ""
        onTriggered: root.contentItem.grabToImage(function (result) {
            result.saveToFile(keys.snapshot);
            console.log("phoneos-keyboard: saved " + keys.snapshot);
            Qt.quit();
        })
    }

    Column {
        anchors.fill: parent
        anchors.margins: root.gap
        spacing: root.gap

        Repeater {
            model: root.rows
            delegate: Row {
                id: keyRow
                required property var modelData
                required property int index
                readonly property real units: {
                    var u = 0;
                    for (var i = 0; i < modelData.length; i++)
                        u += modelData[i].width;
                    return u;
                }
                readonly property real unit: (root.width - root.gap * 2 - root.gap * (Math.max(11, units) - 1)) / Math.max(11, units)
                anchors.horizontalCenter: parent.horizontalCenter
                layoutDirection: keys.rtl ? Qt.RightToLeft : Qt.LeftToRight
                spacing: root.gap

                Repeater {
                    model: keyRow.modelData
                    delegate: Rectangle {
                        id: key
                        required property var modelData
                        required property int index
                        width: keyRow.unit * modelData.width + root.gap * (modelData.width - 1)
                        height: root.keyHeight
                        radius: root.gap * 1.5
                        color: area.pressed ? "#4f8cff"
                             : modelData.kind === "active" ? "#4f8cff"
                             : modelData.kind === "char" || modelData.kind === "space" ? "#30363d" : "#21262d"

                        Text {
                            anchors.centerIn: parent
                            text: key.modelData.label
                            textFormat: Text.PlainText
                            color: "#f0f6fc"
                            font.pixelSize: key.modelData.kind === "char" ? root.keyHeight * 0.45 : root.keyHeight * 0.32
                        }
                        MouseArea {
                            id: area
                            anchors.fill: parent
                            onClicked: keys.press(keyRow.index, key.index)
                        }
                    }
                }
            }
        }
    }
}
