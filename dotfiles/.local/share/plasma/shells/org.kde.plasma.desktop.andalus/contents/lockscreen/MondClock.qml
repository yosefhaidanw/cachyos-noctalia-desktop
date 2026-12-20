/*
    Andalus lock screen clock, after the "Mond" desktop layout (styrish/modernclock):
    a wide-spaced weekday in FN Octahedron, the date and "- HH:MM -" in Poppins.
    Fonts are bundled (fonts/, SIL OFL 1.1, see the OFL-*.txt files).
    SPDX-License-Identifier: GPL-2.0-or-later
*/
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.clock as PlasmaClock

ColumnLayout {
    id: root
    spacing: 0

    readonly property bool softwareRendering: GraphicsInfo.api === GraphicsInfo.Software

    FontLoader { id: octahedron; source: Qt.resolvedUrl("fonts/fn-octahedron-v11.otf") }
    FontLoader { id: poppins; source: Qt.resolvedUrl("fonts/Poppins.ttf") }

    // the same spacing as the desktop widget: n spaces between the letters
    function spaced(s, n) {
        return s.split("").join(" ".repeat(n));
    }

    component Line: Text {
        Layout.alignment: Qt.AlignHCenter
        color: "white"
        textFormat: Text.PlainText
        style: root.softwareRendering ? Text.Outline : Text.Normal
        styleColor: "black"
        renderType: Text.QtRendering
    }

    Line {
        text: root.spaced(Qt.formatDate(timeSource.dateTime, "dddd").toUpperCase(), 1)
        font.family: octahedron.name
        font.pixelSize: 112
    }
    Line {
        Layout.topMargin: 26
        text: root.spaced(Qt.formatDate(timeSource.dateTime, "dd MMMM yyyy").toUpperCase(), 2)
        font.family: poppins.name
        font.pixelSize: 27
    }
    Line {
        Layout.topMargin: 10
        text: root.spaced("- " + Qt.formatTime(timeSource.dateTime, "HH:mm") + " -", 2)
        font.family: poppins.name
        font.pixelSize: 24
        opacity: 0.92
    }

    PlasmaClock.Clock {
        id: timeSource
        trackSeconds: false
    }
}
