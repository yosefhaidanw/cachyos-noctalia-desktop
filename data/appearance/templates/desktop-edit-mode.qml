// Andalus (tweak desktop-refresh): widgets are edited in one place, Andalus's own screen.
//
// Loaded into our copy of Plasma's desktop. While Andalus Studio runs, "Enter Edit Mode" in the
// desktop's menu is Andalus's line instead, and opens the Studio's screen without Plasma's mode
// coming up at all. Plasma's mode still begins when it is asked for (from the Studio's screen, a
// panel's own menu); then it shows Andalus's widgets in their places (KWin hides all but Plasma's
// desktop) and a button that leads back. Without the Studio all is as Plasma has it.
import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PC
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: root

    property var sight: null
    readonly property bool rtl: sight?.rtl ?? false
    readonly property var corona: Plasmoid.containment?.corona ?? null
    readonly property bool editing: corona?.editMode ?? false
    /// Plasma's own line in the menu
    readonly property var stock: Plasmoid.internalAction("desktop edit mode") ?? null
    /// what our line says; "" while no Studio answers
    property string words: ""
    property bool added: false
    readonly property bool ours: words !== "" && stock !== null

    LayoutMirroring.enabled: rtl
    LayoutMirroring.childrenInherit: true

    function call(member, args, then, failed) {
        const reply = DBus.SessionBus.asyncCall({
            "service": "org.andalus.Desktop",
            "path": "/org/andalus/Desktop/EditMode",
            "iface": "org.andalus.Desktop.EditMode",
            "member": member,
            "arguments": args
        });
        reply.finished.connect(() => {
            if (reply.isError) {
                failed?.();
            } else {
                then?.(String(reply.value));
            }
            reply.destroy();
        });
    }

    function ask() {
        words = "";
        if (studio.registered) {
            call("Words", [], text => root.words = text);
        }
    }

    /// One of the two lines, never both. (Ours comes after the desktop's own, where Plasma has it:
    /// so it is added when all of those are.)
    function one() {
        if (stock) {
            stock.visible = editing || !ours && !Plasmoid.immutable;
        }
    }

    onOursChanged: one()
    onEditingChanged: {
        sight = null;
        one();
        if (!editing || !studio.registered) {
            return;
        }
        if (ours) {
            call("Sight", [new DBus.string(Screen.name)], text => root.sight = root.editing ? JSON.parse(text) : null);
        } else {
            // (a Plasma whose menu keeps its own line, or an older Studio: it says where to go)
            call("Enter", [new DBus.string(Screen.name), new DBus.bool(Window.active)], text => {
                const sight = JSON.parse(text);
                if (sight.andalus) {
                    root.corona.editMode = false;
                } else {
                    root.sight = sight;
                }
            });
        }
    }

    DBus.DBusServiceWatcher {
        id: studio
        busType: DBus.BusType.Session
        watchedService: "org.andalus.Desktop"
        onRegisteredChanged: root.ask()
    }

    PlasmaCore.Action {
        id: edit
        text: root.words
        icon.name: "document-edit"
        visible: root.ours && !root.editing
        onTriggered: root.call("Open", [new DBus.string(Screen.name)], null, () => root.corona.editMode = true)
    }

    Component.onCompleted: {
        if (stock) {
            Plasmoid.contextualActionsAboutToShow.connect(() => {
                if (!added) {
                    added = true;
                    Plasmoid.contextualActions.push(edit);
                }
                one();
            });
        }
        ask();
    }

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

    // the way back
    Rectangle {
        readonly property real pad: Kirigami.Units.largeSpacing

        visible: (root.sight?.back ?? "") !== ""
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        anchors.topMargin: Kirigami.Units.gridUnit
        width: row.implicitWidth + 4 * pad
        height: row.implicitHeight + 2 * pad
        radius: Kirigami.Units.gridUnit
        color: Kirigami.Theme.backgroundColor
        border.width: 1
        border.color: Qt.alpha(Kirigami.Theme.textColor, 0.15)

        // clicks beside the button stay here
        MouseArea { anchors.fill: parent }

        RowLayout {
            id: row
            anchors.centerIn: parent
            spacing: parent.pad

            PC.Label {
                text: root.sight?.here ?? ""
                textFormat: Text.PlainText
            }
            PC.Button {
                text: root.sight?.back ?? ""
                icon.name: "document-edit"
                onClicked: {
                    root.call("Open", [new DBus.string(Screen.name)]);
                    root.corona.editMode = false;
                }
            }
        }
    }
}
