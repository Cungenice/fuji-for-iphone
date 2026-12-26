// RX100 VII per-file Sony optical tables.
// Interpolate each Bayer phase independently using Keys cubic (a=-0.75).
fn weights(t:f32)->[f32;4] {
  let s=1.-t;
  [-0.75*t*s*s, 1.-t*t*(2.25-1.25*t), 1.-s*s*(2.25-1.25*s), -0.75*s*t*t]
}

use crate::{formats::tiff::{GenericTiffReader,Value,reader::TiffReader},tags::ExifTag,rawsource::RawSource};
pub(super) struct Profile { dist:Vec<f32>, vig:Vec<f32>, ca:Vec<f32> }
pub(super) fn profile(source:&RawSource)->Option<Profile>{
 let t=GenericTiffReader::new(&mut source.reader(),0,0,None,&[]).ok()?;
 let raw=t.find_first_ifd_with_tag(ExifTag::DistortionCorrParams)?;
 let read=|tag:ExifTag,count:usize,limit:i32|->Option<Vec<f32>>{
   let Value::SShort(v)=&raw.get_entry(tag)?.value else{return None};
   if *v.first()? as usize!=count{return None}
   let a=v.get(1..=count)?;
   if a.iter().any(|&x|i32::from(x).abs()>limit){return None}
   Some(a.iter().map(|&x|x as f32).collect())
 };
 let dist=read(ExifTag::DistortionCorrParams,11,3200)?;
 if dist.windows(2).any(|v|(v[0]-v[1]).abs()>900.) {return None}
 let vig=read(ExifTag::VignettingCorrParams,16,12000).unwrap_or_else(||vec![0.;16]);
 let ca=read(ExifTag::ChromaticAberrationCorrParams,22,12000).unwrap_or_else(||vec![0.;22]);
 Some(Profile{dist,vig,ca})
}
fn interp(a:&[f32],t:f32)->f32 {
 let t=t.clamp(0.,(a.len()-1) as f32);
 let i=(t as usize).min(a.len()-2);
 a[i]+(t-i as f32)*(a[i+1]-a[i])
}
pub(super) fn correct(src:&[u16],profile:Profile)->Vec<u16>{
 let mut dst=vec![0;src.len()];
 let gain:Vec<f32>=profile.vig.iter().map(|x|((x/8192.-1.).exp2()-0.5).exp2()).collect();
 // Preserve the measured geometry for the calibrated wide-angle table.
 let wide=profile.dist==[1136.,1066.,901.,641.,311.,-69.,-485.,-922.,-1364.,-1771.,-2134.];
 for (idx,v) in dst.iter_mut().enumerate(){
    let (x,y)=(idx%5504,idx/5504);
    let (u,w)=(x as f32-2747.5,y as f32-1835.5);
    let r=((u*u+w*w)/(2736.*2736.+1824.*1824.) as f32).sqrt();
    let t=r*10.5-0.5;
    let ca=match (x%2,y%2){(0,0)=>interp(&profile.ca[..11],t),(1,1)=>interp(&profile.ca[11..],t),_=>0.};
    let radius2=r*r;
    let scale=if wide {((-0.04188007*radius2+0.16357085)*radius2-0.32037963)*radius2+1.0664927}
      else {1.+interp(&profile.dist,t)/16384.};
    let k=scale*(1.+ca/2097152.);
    let dx=(u*(k-1.)*0.5).clamp(1.-(x/2) as f32,2749.-(x/2) as f32);
    let dy=(w*(k-1.)*0.5).clamp(1.-(y/2) as f32,1833.-(y/2) as f32);

    let a=weights(dx-dx.floor());
    let b=weights(dy-dy.floor());
    let start=(idx as isize+2*(dx.floor() as isize-1)+11008*(dy.floor() as isize-1)) as usize;
    let mut p=0.;
    for j in 0..4 {
      let row=&src[start+11008*j..][..7];
      p+=b[j]*(a[0]*row[0] as f32+a[1]*row[2] as f32+a[2]*row[4] as f32+a[3]*row[6] as f32);
    }

    *v=((p-800.)*interp(&gain,r*k*15.5-0.5)+800.).round().clamp(0.,15360.) as u16;
 }
 dst
}
