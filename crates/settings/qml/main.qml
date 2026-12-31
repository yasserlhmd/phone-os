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
    readonly property var parts: JSON.parse(settings.parts)
    // A line under the parts list ("" when none), and whether it is good news.
    property string partsNote: ""
    property bool partsGood: false
    readonly property real unit: Math.max(8, Math.min(width, height) / 40)
    property string page: settings.start_page !== "" ? settings.start_page : "home"
    // The network whose password is being asked for ("" when none).
    property string asking: ""

    function open(p) {
        page = p;
        if (p === "pin")
            pinPage.reset();
        if (p === "parts") {
            settings.refresh_parts();
            partsNote = "";
        }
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
                items = [rowWifi, rowLanguage, rowPin, rowParts, rowAbout];
            else if (root.page === "language")
                for (var i = 0; i < langList.count; i++)
                    items.push(langList.itemAtIndex(i));
            else if (root.page === "parts")
                items = partsList.rows();
            else if (root.page === "pin")
                items = pad.keys();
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
                    // From the PIN pad for a part, back to the parts list.
                    root.open(root.page === "pin" && pinPage.part ? "parts" : "home");
                }
            }
        }
        Text {
            anchors.left: backButton.visible ? backButton.right : parent.left
            anchors.leftMargin: root.unit * 2
            anchors.verticalCenter: parent.verticalCenter
            text: root.page === "wifi" ? root.w.wifi : root.page === "language" ? root.w.language : root.page === "pin" ? (pinPage.part ? root.w.parts : root.w.pin) : root.page === "parts" ? root.w.parts : root.page === "about" ? root.w.about : root.w.title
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
                id: rowPin
                objectName: "row-pin"
                label: root.w.pin
                detail: root.w.pin_detail
                onTapped: root.open("pin")
            }
            SettingRow {
                id: rowParts
                objectName: "row-parts"
                visible: root.parts.length > 0
                label: root.w.parts
                detail: root.w.parts_detail
                onTapped: root.open("parts")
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


        // PIN: current, new, new again, on our own number pad (never the
        // keyboard, so the PIN does not go through the shell's typing).
        Item {
            id: pinPage
            anchors.fill: parent
            visible: root.page === "pin"
            property int step: 0          // 0 current, 1 new, 2 again
            property string entered: ""
            property string current: ""
            property string fresh: ""
            property string note: ""
            property bool good: false
            // Set when the pad asks for the PIN to pick a part: {role, id}.
            property var part: null
            readonly property var arabicDigits: ["٠", "١", "٢", "٣", "٤", "٥", "٦", "٧", "٨", "٩"]
            function reset() {
                part = null;
                step = 0;
                entered = current = fresh = "";
                note = "";
                good = false;
            }
            function label(d) {
                return settings.rtl ? arabicDigits[d] : String(d);
            }
            function next() {
                if (entered.length === 0)
                    return;
                if (part) {
                    settings.pick_part(part.role, part.id, entered);
                    entered = "";
                    return;
                }
                if (step === 0) {
                    current = entered;
                    step = 1;
                } else if (step === 1) {
                    fresh = entered;
                    step = 2;
                } else if (entered !== fresh) {
                    note = root.w.pin_mismatch;
                    good = false;
                    step = 1;
                    fresh = "";
                } else {
                    settings.change_pin(current, fresh);
                }
                entered = "";
                if (step !== 0 || note === "")
                    note = step === 1 && fresh === "" && note !== "" ? note : "";
            }
            Connections {
                target: settings
                function onPin_resultChanged() {
                    var r = settings.pin_result;
                    if (r === "")
                        return;
                    pinPage.good = r === "done";
                    if (r === "done") {
                        pinPage.note = root.w.pin_done;
                        pinPage.step = 0;
                        pinPage.current = pinPage.fresh = "";
                    } else if (r === "wrong") {
                        pinPage.note = root.w.pin_wrong;
                        pinPage.step = 0;
                    } else if (r === "weak") {
                        pinPage.note = root.w.pin_weak;
                        pinPage.step = 1;
                    } else if (r.indexOf("wait:") === 0) {
                        pinPage.note = root.w.pin_wait.replace("%1", r.substring(5));
                        pinPage.step = 0;
                    } else {
                        pinPage.note = root.w.pin_failed;
                        pinPage.step = 0;
                    }
                    pinPage.fresh = "";
                }
            }

            Column {
                id: pinTop
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.margins: root.unit * 2
                spacing: root.unit
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: pinPage.part ? root.w.parts_pin : pinPage.step === 0 ? root.w.pin_current : pinPage.step === 1 ? root.w.pin_new : root.w.pin_again
                    textFormat: Text.PlainText
                    color: "#f0f6fc"
                    font.pixelSize: root.unit * 2
                }
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: pinPage.entered.length === 0 ? " " : "●".repeat(pinPage.entered.length)
                    color: "#f0f6fc"
                    font.pixelSize: root.unit * 2.4
                    font.letterSpacing: root.unit * 0.6
                }
                Text {
                    objectName: "pin-note"
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    text: pinPage.note === "" ? " " : pinPage.note
                    textFormat: Text.PlainText
                    color: pinPage.good ? "#3fb950" : "#d29922"
                    font.pixelSize: root.unit * 1.5
                }
            }

            Grid {
                id: pad
                anchors.top: pinTop.bottom
                anchors.topMargin: root.unit
                anchors.horizontalCenter: parent.horizontalCenter
                columns: 3
                spacing: root.unit
                // Number pads keep 1 2 3 left to right in Arabic too, like the
                // lock screen's pad.
                LayoutMirroring.enabled: false
                LayoutMirroring.childrenInherit: true
                readonly property real key: Math.min(root.unit * 6, (pinPage.height - pinTop.height - root.unit * 8) / 4)
                function keys() {
                    var out = [];
                    for (var i = 0; i < padKeys.count; i++)
                        out.push(padKeys.itemAt(i));
                    return out;
                }
                Repeater {
                    id: padKeys
                    // 1-9, then delete, 0, next
                    model: [1, 2, 3, 4, 5, 6, 7, 8, 9, "del", 0, "ok"]
                    Rectangle {
                        required property var modelData
                        objectName: "key-" + modelData
                        width: pad.key * 1.6
                        height: pad.key
                        radius: height / 2
                        color: keyTap.pressed ? "#30363d" : (modelData === "ok" ? "#4f8cff" : "#161b22")
                        Text {
                            anchors.centerIn: parent
                            text: modelData === "del" ? "⌫" : modelData === "ok" ? root.w.next : pinPage.label(modelData)
                            color: "#f0f6fc"
                            font.pixelSize: typeof modelData === "number" ? pad.key * 0.45 : root.unit * 1.6
                        }
                        MouseArea {
                            id: keyTap
                            anchors.fill: parent
                            onClicked: {
                                if (modelData === "del")
                                    pinPage.entered = pinPage.entered.slice(0, -1);
                                else if (modelData === "ok")
                                    pinPage.next();
                                else if (pinPage.entered.length < 16)
                                    pinPage.entered += String(modelData);
                            }
                        }
                    }
                }
            }
        }

        // Answers to picking a part, on the PIN pad or the parts page.
        Connections {
            target: settings
            function onPart_resultChanged() {
                var r = settings.part_result;
                if (r === "")
                    return;
                if (r === "done") {
                    root.partsGood = true;
                    root.partsNote = root.w.parts_done + ". " + root.w.parts_note;
                    if (root.page === "pin")
                        root.page = "parts";
                    pinPage.part = null;
                    reportSoon.restart();
                    return;
                }
                var note = r === "wrong" ? root.w.pin_wrong : r.indexOf("wait:") === 0 ? root.w.pin_wait.replace("%1", r.substring(5)) : root.w.parts_failed;
                if (root.page === "pin") {
                    pinPage.good = false;
                    pinPage.note = note;
                } else {
                    root.partsGood = false;
                    root.partsNote = note;
                }
            }
        }

        // Parts: each role with a choice, its components, the one in use marked.
        Flickable {
            anchors.fill: parent
            visible: root.page === "parts"
            contentHeight: partsList.height
            clip: true
            Column {
                id: partsList
                width: parent.width
                function rows() {
                    var out = [];
                    for (var i = 0; i < partRoles.count; i++) {
                        var col = partRoles.itemAt(i);
                        if (col)
                            out = out.concat(col.rows());
                    }
                    return out;
                }
                Repeater {
                    id: partRoles
                    model: root.parts
                    Column {
                        id: roleCol
                        required property var modelData
                        width: partsList.width
                        function rows() {
                            var out = [];
                            for (var i = 0; i < choiceRows.count; i++)
                                out.push(choiceRows.itemAt(i));
                            return out;
                        }
                        Text {
                            width: parent.width
                            leftPadding: root.unit * 2
                            rightPadding: root.unit * 2
                            topPadding: root.unit * 2
                            bottomPadding: root.unit * 0.5
                            horizontalAlignment: Text.AlignLeft
                            text: root.w["role_" + roleCol.modelData.role] || roleCol.modelData.role
                            textFormat: Text.PlainText
                            color: "#8b949e"
                            font.pixelSize: root.unit * 1.5
                        }
                        Repeater {
                            id: choiceRows
                            model: roleCol.modelData.choices
                            SettingRow {
                                required property var modelData
                                readonly property bool inUse: modelData.id === roleCol.modelData.current
                                objectName: "part-" + modelData.id
                                label: modelData.name
                                detail: inUse ? root.w.in_use : ""
                                strong: inUse
                                onTapped: {
                                    if (inUse)
                                        return;
                                    if (roleCol.modelData.secret) {
                                        root.open("pin");
                                        pinPage.part = {
                                            "role": roleCol.modelData.role,
                                            "id": modelData.id
                                        };
                                    } else {
                                        settings.pick_part(roleCol.modelData.role, modelData.id, "");
                                    }
                                }
                            }
                        }
                    }
                }
                Text {
                    objectName: "parts-note"
                    width: parent.width
                    padding: root.unit * 2
                    horizontalAlignment: Text.AlignLeft
                    wrapMode: Text.Wrap
                    text: root.partsNote === "" ? root.w.parts_note : root.partsNote
                    textFormat: Text.PlainText
                    color: root.partsNote === "" ? "#8b949e" : root.partsGood ? "#3fb950" : "#d29922"
                    font.pixelSize: root.unit * 1.5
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
