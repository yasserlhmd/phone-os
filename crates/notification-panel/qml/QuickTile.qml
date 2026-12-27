// One quick-settings switch: a rounded tile, blue when on.
import QtQuick

Rectangle {
    id: tile
    property string label
    property bool on
    signal toggled

    readonly property real unit: Math.max(8, Math.min(Window.width, Window.height) / 40)
    width: Math.max(unit * 14, name.implicitWidth + unit * 3)
    height: unit * 5
    radius: height / 2
    color: on ? "#4f8cff" : "#21262d"

    Text {
        id: name
        anchors.centerIn: parent
        text: tile.label
        textFormat: Text.PlainText
        color: tile.on ? "#ffffff" : "#c9d1d9"
        font.pixelSize: tile.unit * 1.6
    }
    MouseArea {
        anchors.fill: parent
        onClicked: tile.toggled()
    }
}
