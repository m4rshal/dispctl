use super::PresetDb;
use std::{fs::{self,File,OpenOptions},io::{self,Write},path::{Path,PathBuf}};
use fs2::FileExt;

fn path()->Result<PathBuf,String>{
    let root=std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(root).join("m4rshal").join("dispctl").join("presets.json"))
}
fn load(path:&Path)->Result<PresetDb,String>{
    match fs::read(path){
        Ok(bytes)=>{let db:PresetDb=serde_json::from_slice(&bytes).map_err(|e|format!("Invalid preset file: {e}"))?;db.validate()?;Ok(db)}
        Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(PresetDb::default()),
        Err(e)=>Err(e.to_string())
    }
}
pub fn read()->Result<PresetDb,String>{load(&path()?)}
pub fn update(f:impl FnOnce(&mut PresetDb)->Result<Option<u32>,String>)->Result<Option<u32>,String>{
    let path=path()?;let dir=path.parent().ok_or("Missing preset directory")?;
    fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    let lock:File=OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir.join("presets.lock")).map_err(|e|e.to_string())?;
    FileExt::lock_exclusive(&lock).map_err(|e|e.to_string())?;
    let mut db=load(&path)?;
    let result=f(&mut db)?;db.validate()?;
    let mut tmp=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
    serde_json::to_writer_pretty(&mut tmp,&db).map_err(|e|e.to_string())?;
    tmp.write_all(b"\n").map_err(|e|e.to_string())?;
    tmp.as_file().sync_all().map_err(|e|e.to_string())?;
    tmp.persist(&path).map_err(|e|e.to_string())?;
    Ok(result)
}
