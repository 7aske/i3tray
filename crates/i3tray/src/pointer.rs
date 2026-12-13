use i3tray_ipc::Anchor;

/// Resolve an anchor from the current pointer position (for `--pointer`).
pub fn pointer_anchor() -> Result<Anchor, String> {
    #[cfg(feature = "x11")]
    {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        use x11rb::rust_connection::RustConnection;

        let (conn, screen_num) = RustConnection::connect(None).map_err(|e| e.to_string())?;
        let root = conn.setup().roots[screen_num].root;
        let reply = conn
            .query_pointer(root)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        Ok(Anchor {
            output: None,
            x: i32::from(reply.root_x),
            y: i32::from(reply.root_y),
            w: 1,
            h: 1,
        })
    }
    #[cfg(not(feature = "x11"))]
    {
        Err("x11 feature disabled; cannot read pointer".into())
    }
}
