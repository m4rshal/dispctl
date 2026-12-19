use super::{Command, SCALES, scale_step, Settings};
use std::{mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::{Devices::Display::*, Graphics::Gdi::*};

#[repr(C)]
struct DpiGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min: i32,
    current: i32,
    max: i32,
}
#[repr(C)]
struct DpiSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    relative: i32,
}

struct Display {
    name: [u16; 32],
    primary: bool,
}

fn name_string(name: &[u16]) -> String {
    String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())])
}

fn displays() -> Vec<Display> {
    let mut result = Vec::new();
    for index in 0.. {
        let mut d: DISPLAY_DEVICEW = unsafe { zeroed() };
        d.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(null(), index, &mut d, 0) } == 0 { break; }
        if d.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0
            && d.StateFlags & DISPLAY_DEVICE_MIRRORING_DRIVER == 0 {
            result.push(Display {
                name: d.DeviceName,
                primary: d.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
            });
        }
    }
    result
}

fn mode(d: &Display) -> Result<DEVMODEW, String> {
    let mut m: DEVMODEW = unsafe { zeroed() };
    m.dmSize = size_of::<DEVMODEW>() as u16;
    if unsafe { EnumDisplaySettingsW(d.name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut m) } == 0 {
        return Err("Cannot read current display mode".into());
    }
    Ok(m)
}

fn dpi_info(d: &Display) -> Result<DpiGet, String> {
    for _ in 0..4 {
        let (mut np, mut nm) = (0, 0);
        let rc = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) };
        if rc != 0 { return Err(format!("GetDisplayConfigBufferSizes: {rc}")); }
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = (0..np).map(|_| unsafe { zeroed() }).collect();
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = (0..nm).map(|_| unsafe { zeroed() }).collect();
        let rc = unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), null_mut()) };
        if rc == 122 { continue; }
        if rc != 0 { return Err(format!("QueryDisplayConfig: {rc}")); }
        for path in paths.iter().take(np as usize) {
            let mut source: DISPLAYCONFIG_SOURCE_DEVICE_NAME = unsafe { zeroed() };
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 { continue; }
            if name_string(&source.viewGdiDeviceName) != name_string(&d.name) { continue; }
            let mut dpi: DpiGet = unsafe { zeroed() };
            dpi.header = source.header;
            dpi.header.r#type = -3i32 as _;
            dpi.header.size = size_of::<DpiGet>() as u32;
            let rc = unsafe { DisplayConfigGetDeviceInfo(&mut dpi.header) };
            if rc != 0 { return Err(format!("DPI query unavailable: {rc}")); }
            return Ok(dpi);
        }
        return Err("No active display source matched".into());
    }
    Err("Display configuration changed repeatedly; retry".into())
}

fn select(displays: &[Display], number: Option<u32>) -> Result<&Display, String> {
    displays.iter().find(|d| match number {
        None => d.primary,
        Some(n) => name_string(&d.name) == format!(r"\\.\DISPLAY{n}"),
    }).ok_or_else(|| "Display not found; use dispctl list".into())
}

fn change(d: &Display, m: &DEVMODEW, flags: u32) -> Result<(), String> {
    let rc = unsafe { ChangeDisplaySettingsExW(d.name.as_ptr(), m, null_mut(), flags, null()) };
    if rc != DISP_CHANGE_SUCCESSFUL { return Err(format!("Mode change failed: {rc}")); }
    Ok(())
}
fn current_scale(d: &Display) -> Result<u32, String> {
    let info = dpi_info(d)?;
    info.current.checked_sub(info.min).and_then(|i| usize::try_from(i).ok())
        .and_then(|i| SCALES.get(i)).copied().ok_or("Unknown DPI scale".into())
}
fn set_scale(d: &Display, p: u32) -> Result<(), String> {
    let info = dpi_info(d)?;
    let relative = scale_step(p, info.min, info.max)?;
    if relative == info.current { return Ok(()); }
    let mut packet = DpiSet { header: info.header, relative };
    packet.header.r#type = -4i32 as _;
    packet.header.size = size_of::<DpiSet>() as u32;
    let rc = unsafe { DisplayConfigSetDeviceInfo(&packet.header) };
    if rc != 0 { return Err(format!("DPI change failed: {rc}")); }
    Ok(())
}
pub(super) fn capture(n: Option<u32>) -> Result<Settings, String> {
    let ds = displays();
    let d = select(&ds, n)?;
    let m = mode(d)?;
    Ok(Settings { res: Some((m.dmPelsWidth, m.dmPelsHeight)), hz: Some(m.dmDisplayFrequency), dpi: Some(current_scale(d)?) })
}
pub(super) fn apply(s: Settings, n: Option<u32>) -> Result<(), String> {
    let ds = displays();
    let d = select(&ds, n)?;
    let mut previous = mode(d)?;
    let mut m = previous;
    let old_scale = if let Some(p) = s.dpi {
        let info = dpi_info(d)?;
        scale_step(p, info.min, info.max)?;
        Some(current_scale(d)?)
    } else { None };
    let mode_changed = s.res.is_some() || s.hz.is_some();
    if mode_changed {
        if let Some((w,h)) = s.res { m.dmPelsWidth = w; m.dmPelsHeight = h; }
        if let Some(hz) = s.hz { m.dmDisplayFrequency = hz; }
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        previous.dmFields = m.dmFields;
        change(d, &m, CDS_TEST)?;
        change(d, &m, CDS_UPDATEREGISTRY)?;
    }
    if let Some(p) = s.dpi {
        if let Err(e) = set_scale(d, p) {
            let rollback_mode = if mode_changed { change(d, &previous, CDS_UPDATEREGISTRY) } else { Ok(()) };
            let rollback_dpi = old_scale.map_or(Ok(()), |p| set_scale(d,p));
            return Err(format!("{e}; rollback mode={rollback_mode:?}, dpi={rollback_dpi:?}"));
        }
    }
    Ok(())
}
pub(super) fn run(command: Command) -> Result<(), String> {
    let ds = displays();
    match command {
        Command::List => {
            if ds.is_empty() { return Err("No active displays".into()); }
            for d in &ds {
                let m = mode(d)?;
                let scale = current_scale(d).map_or_else(|_| "unknown".into(), |p| format!("{p}%"));
                println!("{}{} {}x{} {}Hz DPI={}", name_string(&d.name), if d.primary { " (primary)" } else { "" }, m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency, scale);
            }
            Ok(())
        }
        Command::Modes(n) => {
            let d = select(&ds,n)?;
            let mut modes = std::collections::BTreeSet::new();
            for i in 0.. {
                let mut m: DEVMODEW = unsafe { zeroed() };
                m.dmSize = size_of::<DEVMODEW>() as u16;
                if unsafe { EnumDisplaySettingsW(d.name.as_ptr(), i, &mut m) } == 0 { break; }
                modes.insert((m.dmPelsWidth,m.dmPelsHeight,m.dmDisplayFrequency));
            }
            for (w,h,hz) in modes { println!("{w}x{h}@{hz}Hz"); }
            Ok(())
        }
        Command::Apply(s,n) => apply(s,n),
        _ => unreachable!(),
    }
}
