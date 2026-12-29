use pgnvault_core::{CheckedTagPolicy,ChessBaseTagWriter,ParseOptions,extract_record_tags};
fn main(){
 for value in [r"Staunton\Owen",r"Terminal\", "line\n[Result \"0-1\"]", "A\0B",r"A\\B",r#"A\"B"#] {
 let mut old=Vec::new();ChessBaseTagWriter::new(&mut old).push_escaped_tag(b"[Event \"",value); let old_dec=extract_record_tags(&old,0,None,&ParseOptions::default()).map(|(t,_,e)|(t[0].value.clone(),e));
 let mut checked=Vec::new();let res=ChessBaseTagWriter::new(&mut checked).try_push_escaped_tag(b"[Event \"",value,CheckedTagPolicy::ChessBaseChecked);let checked_dec=extract_record_tags(&checked,0,None,&ParseOptions::default()).map(|(t,_,e)|(t.first().map(|x|x.value.clone()),e));
 println!("input={value:?}\nlegacy={:?}; decoded={old_dec:?}\nchecked={:?}; result={res:?}; decoded={checked_dec:?}",String::from_utf8_lossy(&old),String::from_utf8_lossy(&checked));
 }
}
