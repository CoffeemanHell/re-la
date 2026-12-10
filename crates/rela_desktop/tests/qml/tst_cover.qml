// Cover.qml of each built-in theme: the picture is never asked for before its decode size is known (that would load the
// server's full-size original), also when a layout gives the cover its width later.
import QtQuick
import QtTest

Item {
    id: top
    width: 400; height: 400
    TestCase {
        name: "cover"
        when: windowShown

        function find(it) {
            if (it instanceof Image) return it
            for (const c of it.children) { const r = find(c); if (r) return r }
            return null
        }
        function test_size_before_source_data() { return ["basic", "default", "nothing"].map(t => ({ tag: t })) }
        function test_size_before_source(d) {
            const comp = Qt.createComponent("../../themes/" + d.tag + "/Cover.qml")
            compare(comp.status, Component.Ready, comp.errorString())
            const c = createTemporaryObject(comp, top, { url: Qt.resolvedUrl("red.png") })
            const img = find(c)
            const sizes = []
            img.sourceChanged.connect(() => { if (String(img.source) !== "") sizes.push(img.sourceSize.width) })
            compare(String(img.source), "", "no width yet: nothing to load")
            c.width = 170; c.height = 170
            compare(sizes, [256])
            tryCompare(img, "status", Image.Ready)
            c.width = 300; c.height = 300
            compare(img.sourceSize.width, 512)
            compare(sizes, [256], "a new size asks again by itself")
        }
    }
}
