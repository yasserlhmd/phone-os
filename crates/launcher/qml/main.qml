// The home screen. The app list comes from the Rust Launcher object; this
// file lays it out on pages (swipe sideways) with dots showing the page.
// In Arabic the grid fills from the top right and the next page comes in
// from the left, like a book.
import QtQuick
import QtQuick.Window
import org.phoneos.launcher

Window {
    id: root
    visible: true
    visibility: Window.FullScreen
    width: 720
    height: 1280
    title: "phoneos-launcher"
    color: "#1a1a1a"

    Launcher {
        id: launcher
    }

    readonly property var apps: JSON.parse(launcher.apps)
    // The same grid as the shell's own home screen.
    readonly property int columns: 4
    readonly property int cellH: 110
    readonly property int tile: 64
    readonly property int dotsH: 20
    readonly property int rows: Math.max(1, Math.floor((height - dotsH) / cellH))
    readonly property int perPage: rows * columns
    readonly property int pages: Math.max(1, Math.ceil(apps.length / perPage))
    readonly property var palette: ["#2173cc", "#1a9973", "#cc5933", "#8c4db3", "#bf8c1a", "#338ca6"]

    function colourFor(name) {
        var h = 0;
        for (var i = 0; i < name.length; i++)
            h = (h * 31 + name.charCodeAt(i)) >>> 0;
        return palette[h % palette.length];
    }

    // Tell tests where every app's tile is (window coordinates, page from 1).
    function reportPlaces() {
        var cellW = root.width / root.columns;
        for (var i = 0; i < root.apps.length; i++) {
            var slot = i % root.perPage;
            var col = slot % root.columns;
            if (launcher.rtl)
                col = root.columns - 1 - col;
            var x = Math.round(col * cellW + cellW / 2);
            var y = Math.round(Math.floor(slot / root.columns) * root.cellH + 10 + root.tile / 2);
            launcher.report(root.apps[i].program, Math.floor(i / root.perPage) + 1, x, y);
        }
    }
    Timer {
        id: reportSoon
        interval: 300
        onTriggered: root.reportPlaces()
    }
    onWidthChanged: reportSoon.restart()
    onHeightChanged: reportSoon.restart()
    onAppsChanged: reportSoon.restart()
    // New apps may be installed while we run.
    onActiveChanged: if (active) launcher.reload()

    // Screenshot tests: draw once, save a picture, quit.
    Timer {
        interval: 1200
        running: launcher.snapshot !== ""
        onTriggered: root.contentItem.grabToImage(function (result) {
            result.saveToFile(launcher.snapshot);
            console.log("phoneos-launcher: saved " + launcher.snapshot);
            Qt.quit();
        })
    }

    ListView {
        id: pager
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: parent.height - root.dotsH
        orientation: ListView.Horizontal
        layoutDirection: launcher.rtl ? Qt.RightToLeft : Qt.LeftToRight
        snapMode: ListView.SnapOneItem
        highlightRangeMode: ListView.StrictlyEnforceRange
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        model: root.pages
        highlightMoveDuration: 0
        // Open on the asked-for page once there are that many (the window
        // reaches its full size a moment after it starts).
        property bool placed: false
        function place() {
            if (placed || root.pages <= launcher.start_page)
                return;
            currentIndex = launcher.start_page;
            positionViewAtIndex(currentIndex, ListView.Beginning);
            placed = true;
        }
        Component.onCompleted: place()
        Connections {
            target: root
            function onPagesChanged() { pager.place(); }
        }
        onCurrentIndexChanged: launcher.page_shown(currentIndex + 1, root.pages)

        delegate: Item {
            id: pageItem
            required property int index
            width: pager.width
            height: pager.height

            Grid {
                columns: root.columns
                LayoutMirroring.enabled: launcher.rtl
                Repeater {
                    model: Math.max(0, Math.min(root.perPage, root.apps.length - pageItem.index * root.perPage))
                    Item {
                        id: cell
                        required property int index
                        readonly property int appIndex: pageItem.index * root.perPage + index
                        readonly property var app: root.apps[appIndex]
                        // No icon, or one that can't be drawn: a coloured tile with a letter.
                        readonly property bool letter: app.icon === "" || icon.status === Image.Error
                        width: pager.width / root.columns
                        height: root.cellH

                        Rectangle {
                            id: tileBox
                            x: (parent.width - root.tile) / 2
                            y: 10
                            width: root.tile
                            height: root.tile
                            color: cell.letter ? root.colourFor(cell.app.name) : "transparent"
                            Text {
                                anchors.centerIn: parent
                                visible: cell.letter
                                text: cell.app.name.charAt(0).toUpperCase()
                                color: "white"
                                font.pixelSize: 32
                            }
                            Image {
                                id: icon
                                anchors.fill: parent
                                visible: !cell.letter
                                source: cell.app.icon
                                sourceSize.width: root.tile
                                sourceSize.height: root.tile
                                asynchronous: true
                                fillMode: Image.PreserveAspectFit
                            }
                        }
                        Text {
                            anchors.top: tileBox.bottom
                            anchors.topMargin: 4
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: parent.width - 8
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            text: cell.app.name
                            textFormat: Text.PlainText
                            color: "white"
                            font.pixelSize: 14
                        }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: launcher.open(cell.appIndex)
                        }
                    }
                }
            }
        }
    }

    // Page dots: first page on the left in English, on the right in Arabic.
    Row {
        visible: root.pages > 1
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: (root.dotsH - 8) / 2
        spacing: 8
        LayoutMirroring.enabled: launcher.rtl
        Repeater {
            model: root.pages
            Rectangle {
                required property int index
                width: 8
                height: 8
                color: index === pager.currentIndex ? "#ffffff" : "#595959"
            }
        }
    }
}
