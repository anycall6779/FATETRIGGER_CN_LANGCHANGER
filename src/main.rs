#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod build_config;
mod core;
mod detect;
mod gui;
mod pak;
mod voice;
mod hud_source;
use anyhow::{Context, Result, bail};
use std::{fs, path::PathBuf};
fn cli(args: &[String]) -> Result<serde_json::Value> {
    match args.first().map(String::as_str) {
        Some("--self-test") => {
            let out = PathBuf::from(args.get(1).context("출력 폴더가 필요합니다.")?);
            fs::create_dir_all(&out)?;
            let mut profiles = vec![];
            for t in build_config::TEXTS {
                for v in build_config::VOICES {
                    let b = pak::make_pak(t.0, v.0)?;
                    let name = format!("{}_{}.pak", t.0, v.0);
                    let path = out.join(&name);
                    if path.exists() {
                        bail!("출력 파일이 이미 있습니다: {}", path.display());
                    }
                    fs::write(&path, &b)?;
                    profiles.push(serde_json::json!({"text":t.0,"voice":v.0,"file":name,"sha256":pak::sha256(&b)}));
                }
            }
            Ok(
                serde_json::json!({"ok":true,"profiles_generated":profiles.len(),"profiles":profiles}),
            )
        }
        Some("--discover") => Ok(serde_json::json!({"ok":true,"paths":detect::discover()})),
        Some("--inspect") => Ok(
            serde_json::json!({"ok":true,"info":core::inspect(&PathBuf::from(args.get(1).context("게임 경로가 필요합니다.")?))?}),
        ),
        Some("--update-ko") => {
            let root = PathBuf::from(args.get(1).context("게임 경로가 필요합니다.")?);
            let info = core::update_korean(&root)?;
            Ok(serde_json::json!({"ok":true,"translation":core::TRANSLATIONS[0].date,"info":info}))
        }
        Some("--apply") => {
            let root = PathBuf::from(args.get(1).context("게임 경로가 필요합니다.")?);
            let t = args.get(2).context("텍스트 코드가 필요합니다.")?;
            let v = args.get(3).context("음성 코드가 필요합니다.")?;
            let fix = match &args[4..] {
                [] => false,
                [flag] if flag == "--mute-chinese" => true,
                _ => bail!("지원하지 않는 적용 옵션입니다."),
            };
            Ok(serde_json::json!({"ok":true,"info":core::selected(&root,t,v,None,fix)?}))
        }
        Some("--restore") => {
            core::restore(&PathBuf::from(
                args.get(1).context("게임 경로가 필요합니다.")?,
            ))?;
            Ok(serde_json::json!({"ok":true,"restored":true}))
        }
        _ => bail!("지원하지 않는 명령입니다."),
    }
}
fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|x| x == "--ui-smoke") {
        let report = args.get(1).map(PathBuf::from);
        if let Err(e) = gui::run(report) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    if !args.is_empty() {
        let report = args.iter().position(|x| x == "--report").and_then(|i| {
            if i + 1 < args.len() {
                let p = PathBuf::from(args[i + 1].clone());
                args.drain(i..=i + 1);
                Some(p)
            } else {
                None
            }
        });
        let result = cli(&args);
        let ok = result.is_ok();
        let data = match result {
            Ok(v) => v,
            Err(e) => serde_json::json!({"ok":false,"error":format!("{e:#}")}),
        };
        let encoded = serde_json::to_vec_pretty(&data).unwrap_or_default();
        if let Some(path) = report {
            if let Err(e) = fs::write(path, &encoded) {
                eprintln!("{e}");
                std::process::exit(2);
            }
        } else {
            println!("{}", String::from_utf8_lossy(&encoded));
        }
        if !ok {
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = gui::run(None) {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                core::wide(format!("{e:#}")).as_ptr(),
                core::wide("FateLanguageSwitch 실행 오류").as_ptr(),
                windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
                    | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
            );
        }
        std::process::exit(1);
    }
}
