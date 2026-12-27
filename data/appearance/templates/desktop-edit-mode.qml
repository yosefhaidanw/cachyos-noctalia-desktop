// Andalus (tweak desktop-refresh): the desktop's Edit Mode, Andalus's or Plasma's.
//
// Loaded into our copy of Plasma's desktop only while Edit Mode is on. As the mode begins it asks
// Andalus Studio, over the session bus, which of the two is chosen. Andalus: the Studio opens its
// own screen and this mode ends. Plasma: the mode goes on, with Andalus's widgets in their places
// (KWin hides all but Plasma's desktop) and a list that goes over to Andalus. Without the Studio
// it shows nothing, and the mode is Plasma's alone.
import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PC
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: root

    /// ends Edit Mode (main.qml)
    signal leave()

    property var sight: null
    readonly property bool rtl: sight?.rtl ?? false

    LayoutMirroring.enabled: rtl
    LayoutMirroring.childrenInherit: true

    function call(member, args, then) {
        const reply = DBus.SessionBus.asyncCall({
            "service": "org.andalus.Desktop",
            "path": "/org/andalus/Desktop/EditMode",
            "iface": "org.andalus.Desktop.EditMode",
            "member": member,
            "arguments": args
        });
        reply.finished.connect(() => {
            if (then && !reply.isError) {
                then(String(reply.value));
            }
            reply.destroy();
        });
    }

    Component.onCompleted: call("Enter", [new DBus.string(Screen.name), new DBus.bool(Window.active)], text => {
        const sight = JSON.parse(text);
        if (sight.andalus) {
            leave();
        } else {
            root.sight = sight;
        }
    })

    Image {
        anchors.fill: parent
        LayoutMirroring.enabled: false
        source: root.sight?.picture ?? ""
        cache: false
        asynchronous: true
        smooth: true
        mipmap: true
        opacity: status === Image.Ready ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: Kirigami.Units.shortDuration } }
    }

    // the list (its rows are drawn here: a ComboBox's own list takes no clicks in the scaled desktop)
    Rectangle {
        id: box
        property bool open: false
        readonly property real pad: Kirigami.Units.largeSpacing

        visible: (root.sight?.label ?? "") !== ""
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        anchors.topMargin: Kirigami.Units.gridUnit
        width: row.implicitWidth + 4 * pad
        height: row.implicitHeight + 2 * pad
        radius: Kirigami.Units.gridUnit
        color: Kirigami.Theme.backgroundColor
        border.width: 1
        border.color: Qt.alpha(Kirigami.Theme.textColor, 0.15)

        // clicks beside the list stay here
        MouseArea { anchors.fill: parent }

        RowLayout {
            id: row
            anchors.centerIn: parent
            spacing: box.pad

            PC.Label {
                text: root.sight?.label ?? ""
                textFormat: Text.PlainText
            }
            PC.Button {
                id: button
                Layout.preferredWidth: Kirigami.Units.gridUnit * 8
                text: root.sight?.names[0] ?? ""
                icon.name: box.open ? "arrow-up-symbolic" : "arrow-down-symbolic"
                LayoutMirroring.enabled: !root.rtl
                Accessible.name: (root.sight?.label ?? "") + ": " + text
                onClicked: box.open = !box.open
            }
        }

        Rectangle {
            visible: box.open
            LayoutMirroring.enabled: false
            x: row.x + button.x
            anchors.top: parent.bottom
            anchors.topMargin: Kirigami.Units.smallSpacing
            width: button.width
            height: rows.implicitHeight + 2 * Kirigami.Units.smallSpacing
            radius: Kirigami.Units.largeSpacing
            color: Kirigami.Theme.backgroundColor
            border.width: 1
            border.color: box.border.color

            Column {
                id: rows
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                Repeater {
                    model: root.sight?.names ?? []
                    PC.ToolButton {
                        required property int index
                        required property string modelData
                        width: rows.width
                        text: modelData
                        checked: index === 0
                        onClicked: {
                            box.open = false;
                            if (index === 1) {
                                root.call("Use", [new DBus.string("andalus"), new DBus.string(Screen.name)], null);
                                root.leave();
                            }
                        }
                    }
                }
            }
        }
    }
}
