//! 主界面：cpui 即时模式 UI。
//!
//! 托盘常驻：cpui::run_in_background 不开窗口；App::update 首次运行时打开主窗口
//! （--startup 时隐藏），托盘消息 / 后台线程通过 Waker 唤醒 update。

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Mutex;

use cpui::{App, AppControl, Appearance, Options, Style, Ui, Waker, Window};

use crate::app::{app, HookState};
use crate::tray::{self, TrayMsg};

static WAKER: Mutex<Option<Waker>> = Mutex::new(None);
/// steam.cfg 开关的回读状态：0=未操作 1=已禁止更新 2=已恢复更新
static CFG_BLOCK: AtomicU8 = AtomicU8::new(0);

/// 任意线程调用：唤醒 UI（update + 重绘）
pub fn wake() {
    if let Some(w) = WAKER.lock().unwrap().as_ref() {
        w.wake();
    }
}

pub fn set_cfg_block(on: bool) {
    CFG_BLOCK.store(if on { 1 } else { 2 }, Ordering::SeqCst);
    wake();
}

fn main_options(startup: bool) -> Options {
    let o = Options {
        title: "Family Next".to_string(),
        size: (620.0, 600.0),
        min_size: Some((540.0, 520.0)),
        resizable: true,
        centered: true,
        visible: !startup,
        appearance: Appearance::Dark,
        ..Options::default()
    };
    match crate::icon::load_logo_bitmap() {
        Some(logo) => o.icon(logo),
        None => o,
    }
}

fn open_log() {
    let p = app().logger.path().to_string_lossy().into_owned();
    std::thread::spawn(move || {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &p])
            .spawn();
    });
}

pub struct FamilyUi {
    startup: bool,
    opened: bool,
    tray: Receiver<TrayMsg>,
    log_text: String,
    sw: [bool; 3],
    prev: [bool; 3],
}

impl FamilyUi {
    pub fn new(startup: bool, tray: Receiver<TrayMsg>) -> Self {
        let cfg = app().cfg();
        let block = tray_block_now();
        CFG_BLOCK.store(if block { 1 } else { 2 }, Ordering::SeqCst);
        let sw = [cfg.inject_enabled, crate::steam::autostart_enabled(), block];
        FamilyUi {
            startup,
            opened: false,
            tray,
            log_text: String::new(),
            sw,
            prev: sw,
        }
    }

    /// 即时模式：开关直接改本地 bool，这里对比上一帧的值来触发一次性动作（动作均为幂等的「设为 X」）
    fn apply_switches(&mut self) {
        for i in 0..3 {
            if self.sw[i] == self.prev[i] {
                continue;
            }
            let on = self.sw[i];
            self.prev[i] = on;
            match i {
                0 => {
                    app().cfg.lock().unwrap().inject_enabled = on;
                    crate::config::save_inject_enabled(&app().data_dir.join("config.ini"), on);
                    if on {
                        crate::steam::ensure_registry_state(true);
                        crate::log!("{}", crate::tr!("解锁：开", "Unlock: on"));
                        crate::watcher::spawn_inject_now();
                    } else {
                        crate::log!(
                            "{}",
                            crate::tr!(
                                "解锁：关（重启 Steam 后卸载）",
                                "Unlock: off (unloaded after restarting Steam)"
                            )
                        );
                    }
                }
                1 => crate::steam::set_autostart(on),
                2 => {
                    let want = on;
                    std::thread::spawn(move || {
                        let cfg = app().cfg();
                        let Some(path) = crate::steam::steam_cfg_path(&cfg) else {
                            crate::log!(
                                "{}",
                                crate::tr!("找不到 Steam 目录", "Steam directory not found")
                            );
                            set_cfg_block(!want);
                            return;
                        };
                        let now = match crate::steam::write_steam_cfg(&path, want) {
                            Ok(()) => want,
                            Err(err) => {
                                crate::log!(
                                    "{}",
                                    crate::trf!(
                                        "{} steam.cfg 失败（{}），尝试提权",
                                        "Failed to {} steam.cfg ({}), trying elevation",
                                        if want {
                                            crate::tr!("写入", "write")
                                        } else {
                                            crate::tr!("移除", "remove")
                                        },
                                        err
                                    )
                                );
                                crate::steam::run_elevated(if want {
                                    "--set-cfg 1"
                                } else {
                                    "--set-cfg 0"
                                });
                                std::thread::sleep(std::time::Duration::from_millis(900));
                                crate::sys::file_exists(&path)
                            }
                        };
                        if now != want {
                            crate::log!(
                                "{}",
                                crate::tr!(
                                    "未能修改 steam.cfg（文件被占用或拒绝访问）",
                                    "Could not modify steam.cfg (file in use or access denied)"
                                )
                            );
                        } else {
                            crate::log!(
                                "{}",
                                if want {
                                    crate::tr!(
                                        "已禁止 Steam 更新（重启 Steam 生效）",
                                        "Steam updates blocked (takes effect after restarting Steam)"
                                    )
                                } else {
                                    crate::tr!(
                                        "已恢复 Steam 更新（重启 Steam 生效）",
                                        "Steam updates restored (takes effect after restarting Steam)"
                                    )
                                }
                            );
                        }
                        set_cfg_block(crate::sys::file_exists(&path));
                    });
                }
                _ => {}
            }
        }
        // steam.cfg 状态以磁盘为准（提权写入的结果由后台线程回读）
        self.sw[2] = CFG_BLOCK.load(Ordering::SeqCst) == 1;
        self.prev[2] = self.sw[2];
    }
}

fn tray_block_now() -> bool {
    let cfg = app().cfg();
    crate::steam::steam_cfg_path(&cfg).is_some_and(|p| crate::sys::file_exists(&p))
}

/// 单个设置项：左侧「标题 + 说明」占满剩余宽度，开关贴右
fn setting_row(ui: &mut Ui<'_>, value: &mut bool, title: &str, desc: &str, disabled: bool) {
    ui.row()
        .w_fill()
        .items_center()
        .justify_between()
        .gap(16)
        .children(|ui| {
            ui.column().gap(2).w_fill().children(|ui| {
                let t = ui.text(title);
                if disabled {
                    t.muted();
                } else {
                    t.font_medium();
                }
                ui.text(desc).muted().text_sm();
            });
            ui.switch(value, "").aria_label(title).disabled(disabled);
        });
}

impl App for FamilyUi {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(t) = app().logger.take_dirty() {
            self.log_text = t;
        }
        let th = ui.theme();

        let busy = app().restart_busy.load(Ordering::SeqCst);
        let (needs_restart, is_ready) = {
            let h = app().hook.lock().unwrap();
            (h.needs_restart(), matches!(*h, HookState::Ready { .. }))
        };
        let status = app().hook_label();
        let dot = if needs_restart {
            th.warning
        } else if is_ready {
            th.success
        } else {
            th.accent
        };

        ui.column().p(20).gap(12).w_fill().h_fill().children(|ui| {
            // 头部：标题 + 版本徽标
            let th = ui.theme();
            ui.row()
                .w_fill()
                .items_start()
                .justify_between()
                .children(|ui| {
                    ui.column().gap(2).children(|ui| {
                        ui.heading("Family Next");
                        ui.text(crate::tr!(
                            "Steam 家庭库解锁",
                            "Steam family library unlocker"
                        ))
                        .muted()
                        .text_sm();
                    });
                    ui.badge("V2.0 Rust").primary();
                });

            // 状态条：圆点 + 状态文本 +（需要时）徽标
            ui.container(
                Style::row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(10)
                    .px(12)
                    .py(10)
                    .rounded(10)
                    .bg(th.muted)
                    .border(1, th.border),
            )
            .children(|ui| {
                ui.row().items_center().gap(10).children(|ui| {
                    ui.canvas(8, 8).paint(move |p| {
                        p.rounded(cpui::Rect::new(0.0, 0.0, 8.0, 8.0), 4.0, dot);
                    });
                    ui.text(&status).text_sm().font_medium();
                });
                if needs_restart {
                    ui.badge(crate::tr!("需要重启 Steam", "Steam restart required"))
                        .danger();
                }
            });

            // 设置卡片
            ui.container(
                Style::column()
                    .w_fill()
                    .p(16)
                    .gap(12)
                    .rounded(14)
                    .bg(th.surface)
                    .border(1, th.border),
            )
            .children(|ui| {
                let unlock_on = self.sw[0];
                setting_row(
                    ui,
                    &mut self.sw[0],
                    crate::tr!("解锁家庭库", "Unlock family library"),
                    crate::tr!(
                        "注入内置 DLL，激活家庭共享库",
                        "Inject the embedded DLL to activate family sharing"
                    ),
                    false,
                );
                ui.separator();
                setting_row(
                    ui,
                    &mut self.sw[1],
                    crate::tr!("随 Steam 启动解锁", "Unlock when Steam starts"),
                    crate::tr!(
                        "开机后台守候，Steam 一起来就解锁",
                        "Wait in the background and unlock as soon as Steam starts"
                    ),
                    !unlock_on,
                );
                ui.separator();
                setting_row(
                    ui,
                    &mut self.sw[2],
                    crate::tr!("禁止 Steam 更新", "Block Steam updates"),
                    crate::tr!(
                        "写入 steam.cfg，阻止客户端更新检查",
                        "Write steam.cfg to stop client update checks"
                    ),
                    false,
                );
            });

            // 日志标题 + 操作按钮
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .children(|ui| {
                    ui.text(crate::tr!("运行日志", "Activity log"))
                        .muted()
                        .text_sm()
                        .font_medium();
                    ui.row().gap(8).items_center().children(|ui| {
                        if ui
                            .button(if busy {
                                crate::tr!("重启中…", "Restarting…")
                            } else {
                                crate::tr!("重启 Steam", "Restart Steam")
                            })
                            .small()
                            .outline()
                            .disabled(busy)
                            .clicked()
                        {
                            crate::steam::spawn_restart();
                        }
                        if ui
                            .button(crate::tr!("打开日志", "Open log"))
                            .small()
                            .outline()
                            .clicked()
                        {
                            open_log();
                        }
                    });
                });

            // 日志面板：有底色和边框，自动贴底
            ui.container(
                Style::column()
                    .w_fill()
                    .h_fill()
                    .min_h(120)
                    .p(12)
                    .rounded(12)
                    .bg(th.surface)
                    .border(1, th.border),
            )
            .children(|ui| {
                ui.scroll().w_fill().h_fill().stick_to_end().children(|ui| {
                    for line in self
                        .log_text
                        .lines()
                        .rev()
                        .take(300)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                    {
                        let line = line.trim_end_matches('\r');
                        let (ts, rest) = match line.split_once("  ") {
                            Some((a, b)) => (a, b),
                            None => ("", line),
                        };
                        ui.row().w_fill().items_start().gap(8).children(|ui| {
                            if !ts.is_empty() {
                                ui.text(ts).mono().text_sm().muted();
                            }
                            ui.text(rest).text_sm().w_fill();
                        });
                    }
                });
            });
        });

        self.apply_switches();
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        *WAKER.lock().unwrap() = Some(app.waker());

        while let Ok(m) = self.tray.try_recv() {
            match m {
                TrayMsg::Show => app.focus_window(Window::MAIN),
                TrayMsg::OpenLog => open_log(),
                TrayMsg::Quit => {
                    crate::app::app().stop.store(true, Ordering::SeqCst);
                    tray::request_quit();
                    app.quit();
                    return;
                }
            }
        }

        if !self.opened {
            self.opened = true;
            app.open_window(Window::MAIN, main_options(self.startup));
        } else if !app.windows().contains(&Window::MAIN) {
            // 点了标题栏关闭键 = 收进托盘：以隐藏方式重新打开主窗口，托盘双击/「显示主界面」再显示。
            // （不能靠 close_requested 返回 false 拒关：拒关后 update 不会被调用，窗口什么也不会发生）
            app.open_window(Window::MAIN, main_options(true));
        }
    }
}

pub fn run_app(startup: bool, tray: Receiver<TrayMsg>) -> Result<(), cpui::Error> {
    cpui::run_in_background(main_options(startup), FamilyUi::new(startup, tray))
}
