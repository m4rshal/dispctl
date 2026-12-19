use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, process::ExitCode};
mod store;
#[cfg(windows)] mod win;

const SCALES: [u32; 12] = [100,125,150,175,200,225,250,300,350,400,450,500];
const HELP: &str = "dispctl [ID] [--monitor N]\ndispctl list | status | modes [--monitor N]\ndispctl res WIDTHxHEIGHT [--hz N] [--dpi N] [--monitor N]\ndispctl hz N | dpi N [--monitor N]\ndispctl p list | add [WIDTHxHEIGHT] [--res WIDTHxHEIGHT] [--hz N] [--dpi N]\ndispctl p edit ID [--res WIDTHxHEIGHT] [--hz N] [--dpi N]\ndispctl p save [ID] [--monitor N]\ndispctl p rm ID | apply ID [--monitor N]";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(skip_serializing_if="Option::is_none",default)] res: Option<(u32,u32)>,
    #[serde(skip_serializing_if="Option::is_none",default)] hz: Option<u32>,
    #[serde(skip_serializing_if="Option::is_none",default)] dpi: Option<u32>,
}
impl Settings {
    fn validate(self) -> Result<Self,String> {
        if self == Self::default() { return Err("No settings specified".into()); }
        if self.res.is_some_and(|(w,h)| w==0 || h==0) || self.hz==Some(0)
            || self.dpi.is_some_and(|p| !SCALES.contains(&p)) { return Err("Invalid settings".into()); }
        Ok(self)
    }
    fn merge(self, patch: Self) -> Self {
        Self { res: patch.res.or(self.res), hz: patch.hz.or(self.hz), dpi: patch.dpi.or(self.dpi) }
    }
    fn display(self) -> String {
        let mut parts=Vec::new();
        if let Some((w,h))=self.res {
            parts.push(match self.hz { Some(hz)=>format!("{w}x{h}@{hz}Hz"),None=>format!("{w}x{h}") });
        } else if let Some(hz)=self.hz { parts.push(format!("{hz}Hz")); }
        if let Some(p)=self.dpi { parts.push(format!("{p}%")); }
        parts.join(" / ")
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Command { Help, Version, List, Modes(Option<u32>), Apply(Settings,Option<u32>), Presets, Add(Settings), Edit(u32,Settings), Save(Option<u32>,Option<u32>), Remove(u32), Use(u32,Option<u32>) }
fn positive(s:&str)->Result<u32,String> { s.parse::<u32>().ok().filter(|&n|n>0).ok_or_else(||format!("Invalid positive integer: {s}")) }
fn resolution(s:&str)->Result<(u32,u32),String> {
    let (w,h)=s.split_once('x').ok_or("Use WIDTHxHEIGHT")?;
    Ok((positive(w)?,positive(h)?))
}
fn options(mut a:&[&str], mut s:Settings, allow_monitor:bool, allow_settings:bool)->Result<(Settings,Option<u32>),String> {
    let mut monitor=None;
    while !a.is_empty() {
        let [key,value,rest @ ..]=a else { return Err("Missing option value".into()); };
        match *key {
            "--res"|"-r" if allow_settings && s.res.is_none()=>s.res=Some(resolution(value)?),
            "--hz"|"-f" if allow_settings && s.hz.is_none()=>s.hz=Some(positive(value)?),
            "--dpi"|"-d" if allow_settings && s.dpi.is_none()=>s.dpi=Some(positive(value.trim_end_matches('%'))?),
            "--monitor"|"-m" if allow_monitor && monitor.is_none()=>monitor=Some(positive(value)?),
            _=>return Err(format!("Unknown or duplicate option: {key}")),
        }
        a=rest;
    }
    Ok((s,monitor))
}
fn monitor(a:&[&str])->Result<Option<u32>,String>{ Ok(options(a,Settings::default(),true,false)?.1) }
fn parse(a:&[&str])->Result<Command,String>{
    let [cmd, rest @ ..]=a else {return Ok(Command::Presets)};
    match (*cmd,rest) {
        ("help"|"--help"|"-h",[])=>Ok(Command::Help),
        ("version"|"--version"|"-v"|"-V",[])=>Ok(Command::Version),
        ("list"|"status",[])=>Ok(Command::List),
        ("modes",a)=>Ok(Command::Modes(monitor(a)?)),
        ("res"|"hz"|"dpi",[value,a @ ..])=>{
            let mut s=Settings::default();
            match *cmd { "res"=>s.res=Some(resolution(value)?),"hz"=>s.hz=Some(positive(value)?),_=>s.dpi=Some(positive(value.trim_end_matches('%'))?) }
            let (s,n)=options(a,s,true,true)?;
            Ok(Command::Apply(s.validate()?,n))
        }
        ("p"|"preset",[])|("p"|"preset",["list"])=>Ok(Command::Presets),
        ("p"|"preset",["add",a @ ..])=>{
            let mut s=Settings::default();
            let a=if let [value,rest @ ..]=a { if !value.starts_with('-') {s.res=Some(resolution(value)?);rest} else {a} } else {a};
            Ok(Command::Add(options(a,s,false,true)?.0.validate()?))
        }
        ("p"|"preset",["edit",id,a @ ..])=>Ok(Command::Edit(positive(id)?,options(a,Settings::default(),false,true)?.0.validate()?)),
        ("p"|"preset",["save",a @ ..])=>{
            let (id,a)=match a { [id,rest @ ..] if !id.starts_with('-')=>(Some(positive(id)?),rest),_=>(None,a)};
            Ok(Command::Save(id,monitor(a)?))
        }
        ("p"|"preset",["rm"|"remove",id])=>Ok(Command::Remove(positive(id)?)),
        ("p"|"preset",["apply",id,a @ ..])|("p"|"preset",[id,a @ ..])=>Ok(Command::Use(positive(id)?,monitor(a)?)),
        (id,a) if id.bytes().all(|b|b.is_ascii_digit())=>Ok(Command::Use(positive(id)?,monitor(a)?)),
        _=>Err("Invalid command; use --help".into()),
    }
}
#[cfg(any(windows,test))]
fn scale_step(percent:u32,min:i32,max:i32)->Result<i32,String>{
    let index=SCALES.iter().position(|&p|p==percent).ok_or("Invalid scale")? as i32;
    if !(-11..=0).contains(&min)||!(0..=11).contains(&max)||max-min>11 {return Err("Unexpected Windows DPI range".into());}
    let step=index+min;
    if step>max {return Err("Scale unavailable on this display".into());}
    Ok(step)
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetDb { version:u32, next_id:u32, presets:BTreeMap<u32,Settings> }
impl Default for PresetDb {fn default()->Self{Self{version:1,next_id:1,presets:BTreeMap::new()}}}
impl PresetDb {
    fn add(&mut self,s:Settings)->Result<u32,String>{
        let id=self.next_id;
        self.next_id=id.checked_add(1).ok_or("Preset ID exhausted")?;
        self.presets.insert(id,s.validate()?);
        Ok(id)
    }
    fn get(&self,id:u32)->Result<Settings,String>{self.presets.get(&id).copied().ok_or_else(||format!("Preset {id} not found"))}
    fn replace(&mut self,id:u32,s:Settings)->Result<(),String>{self.get(id)?;self.presets.insert(id,s.validate()?);Ok(())}
    fn validate(&self)->Result<(),String>{
        if self.version!=1 || self.next_id==0 || self.presets.keys().any(|&k|k==0||k>=self.next_id){return Err("Invalid preset database".into());}
        for s in self.presets.values(){s.validate()?;} Ok(())
    }
}
fn capture(n:Option<u32>)->Result<Settings,String>{
    #[cfg(windows)] {win::capture(n)}
    #[cfg(not(windows))] {let _=n;Err("Windows is required".into())}
}
fn apply(s:Settings,n:Option<u32>)->Result<(),String>{
    #[cfg(windows)] {win::apply(s,n)}
    #[cfg(not(windows))] {let _=(s,n);Err("Windows is required".into())}
}
fn run(c:Command)->Result<(),String>{
    match c {
        Command::Help=>{println!("{HELP}");Ok(())}
        Command::Version=>{println!("{}",env!("CARGO_PKG_VERSION"));Ok(())}
        Command::Presets=>{let db=store::read()?;for (id,s) in db.presets{println!("{id}, {}",s.display());}Ok(())}
        Command::Use(id,n)=>apply(store::read()?.get(id)?,n),
        Command::Add(s)=>store::update(|db|{let id=db.add(s)?;Ok(Some(id))}).map(|id|println!("Added preset {}",id.unwrap())),
        Command::Edit(id,s)=>store::update(|db|{db.replace(id,db.get(id)?.merge(s))?;Ok(None)}).map(|_|()),
        Command::Remove(id)=>store::update(|db|{db.get(id)?;db.presets.remove(&id);Ok(None)}).map(|_|()),
        Command::Save(id,n)=>{
            let s=capture(n)?;
            let added=store::update(|db|match id{Some(id)=>{db.replace(id,s)?;Ok(None)},None=>db.add(s).map(Some)})?;
            if let Some(id)=added{println!("Added preset {id}");}Ok(())
        }
        Command::Apply(s,n)=>apply(s,n),
        other=>{
            #[cfg(windows)] {win::run(other)}
            #[cfg(not(windows))] {let _=other;Err("Windows is required".into())}
        }
    }
}
fn main()->ExitCode{
    let args:Vec<String>=std::env::args().skip(1).collect();
    match parse(&args.iter().map(String::as_str).collect::<Vec<_>>()).and_then(run){
        Ok(())=>ExitCode::SUCCESS,Err(e)=>{eprintln!("dispctl: {e}");ExitCode::FAILURE}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn commands(){
        assert_eq!(parse(&[]),Ok(Command::Presets));
        assert_eq!(parse(&["2","--monitor","3"]),Ok(Command::Use(2,Some(3))));
        assert_eq!(parse(&["p","save","2","--monitor","3"]),Ok(Command::Save(Some(2),Some(3))));
        assert_eq!(parse(&["p","add","1920x1080","--hz","240"]),Ok(Command::Add(Settings{res:Some((1920,1080)),hz:Some(240),dpi:None})));
    }
    #[test] fn invalid(){
        for a in ["p add 1 1920x1080","p add 1920x1080 --monitor 2","p edit 1 --monitor 2","p add 1920x1080@240","dpi 110","res 0x1080","p edit 2","0","p rm 0","hz 0"]{
            assert!(parse(&a.split_whitespace().collect::<Vec<_>>()).is_err(),"{a}");
        }
    }
    #[test] fn ids(){
        let mut db=PresetDb::default();let s=Settings{hz:Some(240),..Default::default()};
        assert_eq!(db.add(s),Ok(1));assert_eq!(db.add(s),Ok(2));db.presets.remove(&2);
        assert_eq!(db.add(s),Ok(3));assert!(db.replace(2,s).is_err());assert!(db.validate().is_ok());
    }
    #[test] fn relative_scale(){assert_eq!(scale_step(125,-2,3),Ok(-1));assert!(scale_step(500,-2,3).is_err());}
    #[test] fn display(){assert_eq!(Settings{res:Some((1920,1080)),hz:Some(240),dpi:Some(125)}.display(),"1920x1080@240Hz / 125%");}
}
