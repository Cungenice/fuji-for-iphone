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
 // RX100 VII: after the geometric crop, Sony previews show very little
 // residual falloff relative to the sensor. Limit additional compensation
 // smoothly to 0.015 EV to avoid bright halos at large table values.
 let gain:Vec<f32>=profile.vig.iter().map(|x|{
   let stops=(x/8192.-1.).exp2()-0.5;
   (0.015*(stops/0.05).tanh()).exp2()
 }).collect();
 // Preserve the measured geometry for the calibrated wide-angle table.
 let wide=profile.dist==[1136.,1066.,901.,641.,311.,-69.,-485.,-922.,-1364.,-1771.,-2134.];
 // Quartic in squared normalized radius. Fit from matched JPEG/RAW points.
 const W:[[f32;14];5]=[[0.0061358756, 0.0051303199, 0.0087212113, 0.0169085497, 0.0105697734, 0.0170681831, 0.0118141581, 0.0003846181, 0.0006059987, -0.0095652175, -0.0066282533, 0.0019918529, 0.0028174553, 0.0028444671], [-0.0224236192, -0.026605266, -0.0243059738, -0.0155257425, -0.0106700647, -0.0040717744, 0.0049213785, 0.01273103, 0.0264097339, 0.0292655656, 0.032773153, -0.0170688819, -0.0186806258, -0.0163635207], [0.0138361557, 0.0104963608, 0.0077661443, 0.0056455062, 0.0009874381, -0.0056922244, -0.0083478536, -0.0110494001, -0.0087727831, -0.0109951209, -0.0125787886, 0.0229184451, 0.0247565791, 0.0127557738], [-0.0018498655, -0.0022289375, -0.0023988433, -0.0023595829, -0.0027109322, -0.0049154877, -0.0025682715, 0.0004146513, 0.0076489608, 0.0128479277, 0.0178580037, -0.0029990762, -0.0041831499, 0.0045061928], [0.0050249701, 0.005307754, 0.0044685609, 0.0025073909, 0.0001494767, -0.0044320189, -0.0052948552, -0.0057932345, -0.0031351699, -0.0013094776, 1.21797e-05, -0.003021956, -0.0019426876, -0.0004942325]];
 let mut features=[0f32;14];
 for i in 0..11 {features[i]=profile.dist[i]/1000.;}
 features[11]=features[0]*features[0];
 features[12]=features[11]*features[0];
 features[13]=1.;
 let coeff=W.map(|row|row.iter().zip(features).map(|(a,b)|a*b).sum::<f32>());
 let fitted=|q:f32|1.+coeff.iter().rev().fold(0f32,|acc,c|acc*q+c);
 // Reject unusual tables if the predicted warp differs strongly or folds.
 let calibrated=(-850.0..=1140.0).contains(&profile.dist[0]) && (0..=100).all(|j|{
    let r=j as f32/100.;
    let v=fitted(r*r);
    (v-1.-interp(&profile.dist,r*10.5-0.5)/16384.).abs()<0.013
      && (j==0 || r*v>(r-0.01)*fitted((r-0.01)*(r-0.01)))
 });
 for (idx,v) in dst.iter_mut().enumerate(){
    let (x,y)=(idx%5504,idx/5504);
    let (u,w)=(x as f32-2747.5,y as f32-1835.5);
    let r=((u*u+w*w)/(2736.*2736.+1824.*1824.) as f32).sqrt();
    let t=r*10.5-0.5;
    let ca=match (x%2,y%2){(0,0)=>interp(&profile.ca[..11],t),(1,1)=>interp(&profile.ca[11..],t),_=>0.};
    let radius2=r*r;
    let scale=if wide {((-0.04188007*radius2+0.16357085)*radius2-0.32037963)*radius2+1.0664927}
      else if calibrated {fitted(radius2)} else {1.+interp(&profile.dist,t)/16384.};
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

// Keep the camera JPEG intact. The decoder already loaded this same IFD
// for the thumbnail. Bounds-check independently before copying its bytes.
pub(super) fn jpeg<'a>(source:&'a RawSource)->Option<&'a [u8]> {
 let t=GenericTiffReader::new(&mut source.reader(),0,0,None,&[]).ok()?;
 let read=|tag| match &t.root_ifd().get_entry(tag)?.value {
   Value::Long(v) if v.len()==1 => Some(v[0] as usize),
   _ => None,
 };
 let start=read(ExifTag::JPEGInterchangeFormat)?;
 let size=read(ExifTag::JPEGInterchangeFormatLength)?;
 let b=source.buf().get(start..start.checked_add(size)?)?;
 (size<=16*1024*1024 && b.starts_with(&[255,216,255]) && b.ends_with(&[255,217])).then_some(b)
}
