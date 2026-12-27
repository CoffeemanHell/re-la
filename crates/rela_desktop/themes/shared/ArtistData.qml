// One artist: picture and bio, play top songs / artist radio, popular songs, albums, similar artists.
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var scroller // the theme's list or flickable: its place is kept in the history
    property var args
    readonly property var w: Window.window
    property var artist: null
    property var albums: []
    property var info: null    // {bio, similar}: comes after the artist, the server may ask elsewhere for it
    property var topSongs: []
    property bool loading: false
    property bool failed: false
    property var saved: null  // from history: what was loaded and the scroll position
    property real pendingY: -1 // restored once the page is tall enough
    readonly property string bio: info ? info.bio : ""
    readonly property var similar: info ? info.similar : [] // only artists in this library

    function load() {
        loading = true
        failed = false
        Player.ask(root, "artist", { id: args.id }, r => {
            loading = false
            if (!r) return failed = true
            artist = r.artist
            albums = r.albums
            Player.ask(root, "topSongs", { artist: r.artist.name }, t => topSongs = t || [])
        })
        Player.ask(root, "artistInfo", { id: args.id }, r => info = r)
    }
    function radio() { Player.ask(root, "play", { kind: "artistRadio", item: { id: args.id } }, r => {}) }
    function saveState() { return { artist: artist, albums: albums, info: info, topSongs: topSongs, y: scroller.contentY } }
    Component.onCompleted: {
        if (!saved) return load()
        artist = saved.artist
        albums = saved.albums
        info = saved.info
        topSongs = saved.topSongs
        pendingY = saved.y
    }
}
