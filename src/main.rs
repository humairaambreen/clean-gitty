//! Clean Gitty — a calm, clear GitHub app.

mod app;
mod demo;
mod assets;
mod git;
mod github;
mod graph;
mod input;
mod motion;
mod store;
mod suggest;
mod theme;
mod ui;

use gpui::{
    App, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, actions, point, prelude::*, px, size,
};
use gpui_platform::application;

actions!(clean_gitty, [Quit, Dismiss]);

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    application().with_assets(assets::Assets).run(|cx: &mut App| {
        if let Err(e) = cx.text_system().add_fonts(assets::fonts()) {
            log::error!("couldn't load fonts: {e:#}");
        }
        #[cfg(target_os = "macos")]
        set_dock_icon();
        input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("escape", Dismiss, None)]);
        cx.on_action(app::quit);
        #[cfg(target_os = "macos")]
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        #[cfg(not(target_os = "macos"))]
        cx.bind_keys([KeyBinding::new("ctrl-q", Quit, None)]);
        cx.set_menus(vec![Menu { name: "Clean Gitty".into(), items: vec![MenuItem::action("Quit Clean Gitty", Quit)], disabled: false }]);

        let demo = store::demo_dir().is_some();
        let bounds = if demo { Bounds::new(point(px(60.), px(60.)), size(px(1280.), px(720.))) } else { Bounds::centered(None, size(px(1380.), px(860.)), cx) };
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Clean Gitty".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(16.), px(18.))),
                }),
                window_background: if demo { WindowBackgroundAppearance::Opaque } else { WindowBackgroundAppearance::Blurred },
                window_min_size: Some(if demo { size(px(900.), px(500.)) } else { size(px(1080.), px(680.)) }),
                app_id: Some("dev.cleangitty.app".into()),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| app::CleanGitty::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// Show the cat in the Dock and app switcher, even when run as a bare binary.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::AnyThread;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let data = NSData::with_bytes(assets::ICON_PNG);
    if let Some(img) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&img)) };
    }
}
