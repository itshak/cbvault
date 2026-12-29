use cbvault::{bridge::{Database,GameBuf,ReadMode},pgn::PgnOptions};
use cbvault_fixtures::{TempDb,classic,twocbh};
use pgnvault_core::{ParseOptions,extract_record_tags,compute_stats};
fn main(){
 for value in [r"Staunton\Owen",r"Terminal\", "Line\nBreak", "Carriage\rReturn", "A\0B",r"A\\B",r#"A\"B"#] {
 let mut c=classic::Builder::new();let player=c.player(value,"");let rec=classic::move_record(0,None,None,&classic::encode(&gigachess::Board::startpos(),&[classic::Tok::Mv("e2e4"),classic::Tok::End],0,false));c.game(&rec)[0x09..0x0c].copy_from_slice(&player.to_be_bytes()[1..]);let old=c.write("legacy-tag-probe-cbh");
 let mut m=twocbh::Builder::new();let player=m.player(value,"");let at=m.moves(1,&twocbh::words(&mut gigachess::Board::startpos(),"e2e4"));twocbh::set_entities(m.game(at),player,-1,-1);let new=TempDb::create("legacy-tag-probe-2cbh");m.write_to(&new);
 for p in [old.path(".cbh"),new.path(".2cbh")] {
 let db=Database::open_with_mode(&p,ReadMode::Positioned).unwrap();let mut buf=GameBuf::new();let result=db.game_pgn_with_options(1,&mut buf,true,PgnOptions::default());
 match result {Ok(pgn)=>{let tags=extract_record_tags(pgn.as_bytes(),0,None,&ParseOptions::default()).map(|(t,_,_)|t.iter().find(|t|t.name=="White").map(|t|t.value.clone()));let stats=compute_stats(pgn.as_bytes(),&ParseOptions::default());println!("{} {value:?} output={pgn:?} tags={tags:?} stats={stats:?}",p.extension().unwrap().to_string_lossy());},Err(e)=>println!("{} {value:?} native_error={e:?}",p.extension().unwrap().to_string_lossy())}
 }
 }
}
