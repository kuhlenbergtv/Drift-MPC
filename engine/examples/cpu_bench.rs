use drift_engine::Drift;
use std::path::PathBuf;
use std::time::Instant;
fn fresh() -> Drift { Drift::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap() }
fn hash(h:&mut u64,b:&[[f32;2]]){ for s in b { for x in s { *h^=x.to_bits() as u64; *h=h.wrapping_mul(0x100000001b3); } } }
fn run(name:&str, notes:&[u8], worst:bool){
 let mut m=fresh();
 if worst { for (k,v) in [("attack","0.01"),("sustain","0.7"),("decay","2"),("layer_mix","1"),("sub_level","1"),("drive","0.8"),("ensemble_mix","1"),("chorus_mix","1"),("mod2_mix","1"),("delay_mix","0.8"),("reverb_mix","1"),("shimmer","1"),("lfo_pan","1"),("movement","1")] { m.set_param_str(k,v); } }
 for &n in notes { m.push_midi(&[0x90,n,110]); }
 for _ in 0..100 { m.render_block(512); }
 let voices=m.voices();
 let mut best=f64::MAX; let mut h=0xcbf29ce484222325u64;
 for _ in 0..5 {
   let t=Instant::now();
   for _ in 0..1000 { let b=m.render_block(512); hash(&mut h,&b); }
   best=best.min(t.elapsed().as_secs_f64());
 }
 let secs=1000.0*512.0/44100.0;
 println!("{name} voices={voices} cpu_frac={:.6} elapsed={:.4} hash={h:016x}",best/secs,best);
}
fn main(){
 run("idle",&[],false);
 run("chord3",&[48,52,55],false);
 run("notes8",&[36,43,48,52,55,60,64,67],false);
 run("worst16",&[36,38,40,43,45,48,50,52,55,57,60,62,64,67,69,72],true);
}
