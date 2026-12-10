// The average color of a cover (source: "image://cover/<id>" or a plain image URL), for an accent that follows the
// playing song. Transparent while there is none. Drawn at 16x16 on a canvas no one sees, which must still sit in the
// window: a canvas outside a scene never paints.
import QtQuick

Item {
    id: cc
    property url source
    readonly property color color: _color
    property color _color: "transparent"
    width: 16; height: 16
    opacity: 0
    enabled: false

    property url _last // the cover asked for before this one: dropped even if it is still loading
    onSourceChanged: {
        _color = "transparent"
        if (String(_last) !== "" && _last !== source)
            canvas.unloadImage(_last)
        _last = source
        if (String(source) === "")
            return
        if (!canvas.isImageLoaded(source))
            canvas.loadImage(source, Qt.size(64, 64)) // never the full-size original: 16x16 is all that is drawn
        canvas.requestPaint() // a cover Qt still holds may come back without imageLoaded; onPaint waits for the rest
    }
    Canvas {
        id: canvas
        anchors.fill: parent
        renderTarget: Canvas.Image
        renderStrategy: Canvas.Immediate
        onImageLoaded: requestPaint()
        onPaint: {
            const src = cc.source
            if (String(src) === "" || !isImageLoaded(src))
                return
            const ctx = getContext("2d")
            ctx.clearRect(0, 0, 16, 16)
            ctx.drawImage(src, 0, 0, 16, 16)
            const d = ctx.getImageData(0, 0, 16, 16).data
            let r = 0, g = 0, b = 0, n = 0
            for (let i = 0; i < d.length; i += 4) {
                if (d[i + 3] < 128)
                    continue
                r += d[i]; g += d[i + 1]; b += d[i + 2]; n++
            }
            cc._color = n ? Qt.rgba(r / n / 255, g / n / 255, b / n / 255, 1) : "transparent"
            if (isImageLoaded(src))
                unloadImage(src) // one cover at a time: no cache growing with every song
        }
    }
}
