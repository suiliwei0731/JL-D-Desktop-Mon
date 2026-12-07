// 发布版不显示额外控制台窗口。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    livemon_manager_lib::run();
}
