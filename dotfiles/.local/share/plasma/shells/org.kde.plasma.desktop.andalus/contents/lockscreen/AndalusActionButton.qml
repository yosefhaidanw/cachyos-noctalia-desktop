/*
    SPDX-FileCopyrightText: 2026 Andalus desktop
    SPDX-License-Identifier: LGPL-2.0-or-later
*/
// Andalus: a quiet round glass button (icon only, its name as a tooltip), in place of
// Breeze's large ActionButton. Same API: text, icon.name, onClicked, visible.
import QtQuick
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

PlasmaComponents3.AbstractButton {
    id: root
    readonly property string plainText: text.replace("&", "")

    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    implicitWidth: 46
    implicitHeight: 46
    padding: 0
    opacity: hovered || activeFocus ? 1 : 0.62
    Behavior on opacity { NumberAnimation { duration: 150 } }

    Accessible.name: plainText

    background: Rectangle {
        radius: width / 2
        color: Qt.rgba(1, 1, 1, root.down ? 0.26 : (root.hovered || root.activeFocus ? 0.17 : 0.08))
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, root.activeFocus ? 0.45 : 0.18)
        Behavior on color { ColorAnimation { duration: 150 } }
    }
    contentItem: Item {
        Kirigami.Icon {
            anchors.centerIn: parent
            width: 20
            height: 20
            source: root.icon.name
            color: "white"
            isMask: true
        }
    }

    PlasmaComponents3.ToolTip.text: plainText
    PlasmaComponents3.ToolTip.visible: hovered
    PlasmaComponents3.ToolTip.delay: 400

    Keys.onEnterPressed: clicked()
    Keys.onReturnPressed: clicked()
}
