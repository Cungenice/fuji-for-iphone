// RX100 VII 9 mm only. Inverse radial fit to the camera JPEG.
// Interpolate each Bayer phase independently using Keys cubic (a=-0.75).
fn weights(t:f32)->[f32;4] {
  let s=1.-t;
  [-0.75*t*s*s, 1.-t*t*(2.25-1.25*t), 1.-s*s*(2.25-1.25*s), -0.75*s*t*t]
}
pub(super) fn correct(src:&[u16])->Vec<u16>{
  let mut dst=vec![0;src.len()];
  let stops=[0.,0.,0.,0.,0.,0.,0.,0.,154.,443.,856.,1592.,2840.,4668.,6021.,6021.];
  for (idx,v) in dst.iter_mut().enumerate(){
    let (x,y)=(idx%5504,idx/5504);
    let (u,w)=(x as f32-2747.5,y as f32-1835.5);
    let r=(u*u+w*w)/(2736.*2736.+1824.*1824.);
    let k=((-0.04188007*r+0.16357085)*r-0.32037963)*r+1.0664927;
    let dx=u*(k-1.)*0.5;
    let dy=w*(k-1.)*0.5;
    let a=weights(dx-dx.floor());
    let b=weights(dy-dy.floor());
    let start=(idx as isize+2*(dx.floor() as isize-1)+11008*(dy.floor() as isize-1)) as usize;
    let mut p=0.;
    for j in 0..4 {
      let row=&src[start+11008*j..][..7];
      p+=b[j]*(a[0]*row[0] as f32+a[1]*row[2] as f32+a[2]*row[4] as f32+a[3]*row[6] as f32);
    }
    let t=(r.sqrt()*k*15.).min(15.);
    let m=(t as usize).min(14);
    let g=stops[m]+(t-m as f32)*(stops[m+1]-stops[m]);
    *v=((p-800.)*(g/8192.).exp2()+800.).round().clamp(0.,15360.) as u16;
  }
  dst
}
