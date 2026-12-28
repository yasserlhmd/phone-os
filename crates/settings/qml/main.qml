// The Settings app. All words and lists come from the Rust Settings object;
// this file only lays them out. Network names are shown as plain text.
import QtQuick
import QtQuick.Window
import org.phoneos.settings

Window {
    id: root
    visible: true
    visibility: Window.FullScreen
    width: 720
    height: 1280
    title: "phoneos-settings"
    color: "#0d1117"
    LayoutMirroring.enabled: settings.rtl
    LayoutMirroring.childrenInherit: true

    Settings {
        id: settings
    }

    readonly property var w: JSON.parse(settings.words)
    readonly property var nets: JSON.parse(settings.networks)
    readonly property var langs: JSON.parse(settings.languages)
    readonly property real unit: Math.max(8, Math.min(width, height) / 40)
    property string page: settings.start_page !== "" ? settings.start_page : "home"
    // The network whose password is being asked for ("" when none).
    property string asking: ""

    function open(p) {
        page = p;
        if (p === "wifi") {
            settings.scan();
            settings.refresh();
        }
        reportSoon.restart();
    }

    // Tell tests where the controls of the page on screen are.
    Timer {
        id: reportSoon
        interval: 300
        onTriggered: {
            var items = [];
            if (root.page === "home")
                items = [rowWifi, rowLanguage, rowAbout];
            else if (root.page === "language")
                for (var i = 0; i < langList.count; i++)
                    items.push(langList.itemAtIndex(i));
            for (var j = 0; j < items.length; j++) {
                var it = items[j];
                if (!it)
                    continue;
                var c = it.mapToItem(root.contentItem, it.width / 2, it.height / 2);
                settings.report(it.objectName, Math.round(c.x), Math.round(c.y));
            }
        }
    }
    onActiveChanged: if (active) reportSoon.restart()
    onWidthChanged: reportSoon.restart()
    onHeightChanged: reportSoon.restart()
    Component.onCompleted: open(page)

    Timer {
        interval: 3000
        running: root.page === "wifi"
        repeat: true
        onTriggered: settings.refresh()
    }

    // Screenshot tests: draw once, save a picture, quit.
    Timer {
        interval: 1200
        running: settings.snapshot !== ""
        onTriggered: root.contentItem.grabToImage(function (result) {
            result.saveToFile(settings.snapshot);
            console.log("phoneos-settings: saved " + settings.snapshot);
            Qt.quit();
        })
    }

    // Header: back button and the page title.
    Item {
        id: header
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: root.unit * 7
        Text {
            id: backButton
            visible: root.page !== "home"
            objectName: "back"
            anchors.left: parent.left
            anchors.leftMargin: root.unit * 2
            anchors.verticalCenter: parent.verticalCenter
            // An arrow that points back: left in English, right in Arabic.
            text: settings.rtl ? "→" : "←"
            color: "#4f8cff"
            font.pixelSize: root.unit * 2.6
            MouseArea {
                anchors.fill: parent
                anchors.margins: -root.unit
                onClicked: {
                    root.asking = "";
                    root.open("home");
                }
            }
        }
        Text {
            anchors.left: backButton.visible ? backButton.right : parent.left
            anchors.leftMargin: root.unit * 2
            anchors.verticalCenter: parent.verticalCenter
            text: root.page === "wifi" ? root.w.wifi : root.page === "language" ? root.w.language : root.page === "about" ? root.w.about : root.w.title
            textFormat: Text.PlainText
            color: "#f0f6fc"
            font.pixelSize: root.unit * 2.6
            font.bold: true
        }
    }

    // A row in a list: a title, a line under it, a tap action.
    component SettingRow: Rectangle {
        id: row
        property string label
        property string detail
        property bool strong: false
        signal tapped
        width: parent ? parent.width : 0
        height: root.unit * (detail !== "" ? 7 : 6)
        color: tap.pressed ? "#161b22" : "transparent"
        Column {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: root.unit * 2
            anchors.rightMargin: root.unit * 2
            anchors.verticalCenter: parent.verticalCenter
            spacing: root.unit * 0.3
            Text {
                width: parent.width
                text: row.label
                textFormat: Text.PlainText
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignLeft
                color: row.strong ? "#4f8cff" : "#f0f6fc"
                font.pixelSize: root.unit * 1.9
            }
            Text {
                width: parent.width
                visible: row.detail !== ""
                text: row.detail
                textFormat: Text.PlainText
                horizontalAlignment: Text.AlignLeft
                color: "#8b949e"
                font.pixelSize: root.unit * 1.4
            }
        }
        Rectangle {
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: root.unit * 2
            height: 1
            color: "#21262d"
        }
        MouseArea {
            id: tap
            anchors.fill: parent
            onClicked: row.tapped()
        }
    }

    Item {
        id: body
        anchors.top: header.bottom
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right

        // Home: the list of pages.
        Column {
            anchors.fill: parent
            visible: root.page === "home"
            SettingRow {
                id: rowWifi
                objectName: "row-wifi"
                label: root.w.wifi
                detail: settings.wifi_state === "off" ? root.w.wifi_off : ""
                onTapped: root.open("wifi")
            }
            SettingRow {
                id: rowLanguage
                objectName: "row-language"
                label: root.w.language
                detail: {
                    for (var i = 0; i < root.langs.length; i++)
                        if (root.langs[i].picked)
                            return root.langs[i].name;
                    return "";
                }
                onTapped: root.open("language")
            }
            SettingRow {
                id: rowAbout
                objectName: "row-about"
                label: root.w.about
                onTapped: root.open("about")
            }
        }

        // Wi-Fi: a switch, then the networks.
        Item {
            anchors.fill: parent
            visible: root.page === "wifi"

            Rectangle {
                id: wifiSwitchRow
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                height: root.unit * 6
                color: "#161b22"
                visible: settings.wifi_state === "on" || settings.wifi_state === "off"
                Text {
                    anchors.left: parent.left
                    anchors.leftMargin: root.unit * 2
                    anchors.verticalCenter: parent.verticalCenter
                    text: root.w.wifi
                    textFormat: Text.PlainText
                    color: "#f0f6fc"
                    font.pixelSize: root.unit * 1.9
                }
                Rectangle {
                    id: toggle
                    objectName: "wifi-switch"
                    anchors.right: parent.right
                    anchors.rightMargin: root.unit * 2
                    anchors.verticalCenter: parent.verticalCenter
                    width: root.unit * 5.5
                    height: root.unit * 3
                    radius: height / 2
                    color: settings.wifi_state === "on" ? "#4f8cff" : "#30363d"
                    Rectangle {
                        width: parent.height - root.unit * 0.6
                        height: width
                        radius: width / 2
                        anchors.verticalCenter: parent.verticalCenter
                        // The knob sits at the "on" end (right, or left in Arabic).
                        x: (settings.wifi_state === "on") !== settings.rtl ? parent.width - width - root.unit * 0.3 : root.unit * 0.3
                        color: "#ffffff"
                    }
                    MouseArea {
                        anchors.fill: parent
                        anchors.margins: -root.unit
                        onClicked: settings.switch_wifi(settings.wifi_state !== "on")
                    }
                }
            }

            Text {
                id: wifiMessage
                anchors.top: wifiSwitchRow.visible ? wifiSwitchRow.bottom : parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.margins: root.unit * 2
                visible: text !== ""
                text: settings.message
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                horizontalAlignment: Text.AlignLeft
                color: "#d29922"
                font.pixelSize: root.unit * 1.5
            }

            Text {
                anchors.centerIn: parent
                width: parent.width - root.unit * 4
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                visible: text !== ""
                text: settings.wifi_state === "none" ? root.w.no_wifi
                    : settings.wifi_state === "unavailable" ? root.w.no_network_service
                    : settings.wifi_state === "off" ? root.w.wifi_off
                    : root.nets.length === 0 ? root.w.searching : ""
                textFormat: Text.PlainText
                color: "#8b949e"
                font.pixelSize: root.unit * 1.8
            }

            ListView {
                anchors.top: wifiMessage.visible ? wifiMessage.bottom : (wifiSwitchRow.visible ? wifiSwitchRow.bottom : parent.top)
                anchors.topMargin: root.unit
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: parent.right
                clip: true
                visible: settings.wifi_state === "on"
                model: root.nets
                delegate: SettingRow {
                    required property var modelData
                    objectName: "net-" + modelData.ssid
                    label: modelData.ssid
                    strong: modelData.active
                    detail: (modelData.active ? root.w.connected + " · " : modelData.known ? root.w.saved + " · " : "")
                        + (modelData.secure ? root.w.secured : root.w.open)
                        + "  " + "▂▄▆█".substring(0, Math.max(1, modelData.bars))
                    onTapped: {
                        if (modelData.active || modelData.known && !modelData.active) {
                            if (modelData.active)
                                root.asking = "forget:" + modelData.ssid;
                            else
                                settings.join(modelData.ssid, "");
                        } else if (modelData.secure) {
                            password.text = "";
                            root.asking = modelData.ssid;
                            password.forceActiveFocus();
                        } else {
                            settings.join(modelData.ssid, "");
                        }
                    }
                }
            }
        }

        // Language: pick one; it applies after a restart.
        Column {
            anchors.fill: parent
            visible: root.page === "language"
            spacing: 0
            ListView {
                id: langList
                width: parent.width
                height: contentHeight
                interactive: false
                model: root.langs
                delegate: SettingRow {
                    required property var modelData
                    objectName: "lang-" + modelData.tag
                    label: (modelData.picked ? "✓  " : "") + modelData.name
                    strong: modelData.picked
                    onTapped: settings.pick_language(modelData.tag)
                }
            }
            Item {
                width: parent.width
                height: root.unit * 2
            }
            Text {
                anchors.left: parent.left
                anchors.leftMargin: root.unit * 2
                width: parent.width - root.unit * 4
                wrapMode: Text.Wrap
                horizontalAlignment: Text.AlignLeft
                text: root.w.language_note
                textFormat: Text.PlainText
                color: "#8b949e"
                font.pixelSize: root.unit * 1.5
            }
            Item {
                width: parent.width
                height: root.unit * 2
            }
            Rectangle {
                objectName: "restart"
                visible: settings.restart_needed
                // Anchors (not x) so the button moves to the right in Arabic.
                anchors.left: parent.left
                anchors.leftMargin: root.unit * 2
                width: restartText.implicitWidth + root.unit * 4
                height: root.unit * 5
                radius: height / 2
                color: "#4f8cff"
                Text {
                    id: restartText
                    anchors.centerIn: parent
                    text: root.w.restart
                    textFormat: Text.PlainText
                    color: "#ffffff"
                    font.pixelSize: root.unit * 1.7
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: settings.restart_phone()
                }
            }
        }

        // About.
        Column {
            anchors.fill: parent
            visible: root.page === "about"
            SettingRow {
                label: root.w.version
                detail: "phone-os " + settings.version
            }
        }
    }

    // Asks for a network's password, or whether to forget the connected one.
    Rectangle {
        anchors.fill: parent
        visible: root.asking !== ""
        color: "#cc000000"
        MouseArea {
            anchors.fill: parent
        }
        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: root.unit * 2
            anchors.topMargin: root.unit * 10
            height: dialog.height + root.unit * 4
            radius: root.unit
            color: "#161b22"
            border.color: "#30363d"
            Column {
                id: dialog
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: root.unit * 2
                spacing: root.unit * 1.5
                readonly property bool forgetting: root.asking.indexOf("forget:") === 0
                readonly property string ssid: forgetting ? root.asking.substring(7) : root.asking
                Text {
                    width: parent.width
                    text: dialog.ssid
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    horizontalAlignment: Text.AlignLeft
                    color: "#f0f6fc"
                    font.pixelSize: root.unit * 2
                    font.bold: true
                }
                Rectangle {
                    visible: !dialog.forgetting
                    width: parent.width
                    height: root.unit * 5
                    radius: root.unit * 0.6
                    color: "#0d1117"
                    border.color: password.activeFocus ? "#4f8cff" : "#30363d"
                    TextInput {
                        id: password
                        anchors.fill: parent
                        anchors.margins: root.unit
                        verticalAlignment: TextInput.AlignVCenter
                        echoMode: TextInput.Password
                        inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
                        color: "#f0f6fc"
                        font.pixelSize: root.unit * 1.8
                        onAccepted: connectButton.go()
                    }
                    Text {
                        anchors.fill: password
                        verticalAlignment: Text.AlignVCenter
                        horizontalAlignment: Text.AlignLeft
                        visible: password.text === ""
                        text: root.w.password
                        color: "#6e7681"
                        font.pixelSize: root.unit * 1.8
                    }
                }
                Item {
                    width: parent.width
                    height: root.unit * 4.5
                    Text {
                        anchors.left: parent.left
                        anchors.verticalCenter: parent.verticalCenter
                        text: root.w.cancel
                        color: "#8b949e"
                        font.pixelSize: root.unit * 1.8
                        MouseArea {
                            anchors.fill: parent
                            anchors.margins: -root.unit
                            onClicked: root.asking = ""
                        }
                    }
                    Text {
                        id: connectButton
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        text: dialog.forgetting ? root.w.forget : root.w.connect
                        color: dialog.forgetting ? "#f85149" : "#4f8cff"
                        font.pixelSize: root.unit * 1.8
                        font.bold: true
                        function go() {
                            if (dialog.forgetting)
                                settings.forget(dialog.ssid);
                            else
                                settings.join(dialog.ssid, password.text);
                            password.text = "";
                            root.asking = "";
                        }
                        MouseArea {
                            anchors.fill: parent
                            anchors.margins: -root.unit
                            onClicked: connectButton.go()
                        }
                    }
                }
            }
        }
    }
}
