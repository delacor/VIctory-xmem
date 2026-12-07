
#[cfg(test)]
#[test]
#[ignore = "independent original/candidate command-list phase diagnostic"]
fn pr_dr27_empty_causal() {
    use std::{hint::black_box,time::Instant};
    let _turn=crate::indirect::tests::warp_turn();
    let host=host().expect("WARP host");
    let (a,ap)=host.shared_buffer(65536).expect("producer");
    let (b,bp)=host.shared_buffer(65536).expect("consumer");
    let pattern:Vec<u8>=(0..65536usize).map(|i|(i.wrapping_mul(13)^(i>>8)) as u8).collect();
    unsafe{std::ptr::copy_nonoverlapping(pattern.as_ptr(),ap,pattern.len());}
    for (case,n,empty) in [("single",1usize,0usize),("active",32,0),("mixed",64,48),("empty",64,64)] {
        let lists:Vec<_>=(0..n).map(|_|host.new_list().unwrap()).collect();
        for list in &lists {list.close();}
        let refs=lists.iter().collect::<Vec<_>>();
        let run=|profile:bool| {
            unsafe{std::ptr::write_bytes(bp,0,65536);}
            let before=*host.submitted.lock().unwrap();
            let start=Instant::now();
            let mut phases=[0u128;4];
            for turn in 0..4 {
                for (i,list) in lists.iter().enumerate() {
                    let phase=profile.then(Instant::now);
                    list.reset();
                    if let Some(t)=phase {phases[0]+=t.elapsed().as_nanos();}
                    let phase=profile.then(Instant::now);
                    if (i+turn)%n>=empty {
                        unsafe{
                            list.list.CopyBufferRegion(&b,0,&a,0,65536);
                            list.list.barriers(&[crate::indirect::uav_barrier()]);
                        }
                    }
                    if let Some(t)=phase {phases[1]+=t.elapsed().as_nanos();}
                    let phase=profile.then(Instant::now);
                    list.close();
                    if let Some(t)=phase {phases[2]+=t.elapsed().as_nanos();}
                }
                let phase=profile.then(Instant::now);
                host.execute(black_box(&refs));
                if let Some(t)=phase {phases[3]+=t.elapsed().as_nanos();}
            }
            let total=start.elapsed().as_nanos();
            assert_eq!(*host.submitted.lock().unwrap(),before+4);
            assert!(unsafe{host.fence.GetCompletedValue()}>=before+4);
            let out=unsafe{std::slice::from_raw_parts(bp,65536)};
            if empty==n {assert!(out.iter().all(|&b|b==0));}
            else {assert_eq!(out,&pattern[..]);}
            assert!(unsafe{host.device.GetDeviceRemovedReason()}.is_ok());
            (total,phases)
        };
        run(false);run(true);
        for profile in [false,true] {
            for _ in 0..4 {
                let (total,p)=run(profile);
                println!("DR27_EMPTY_CAUSAL {case} {profile} {total} {} {} {} {}",p[0],p[1],p[2],p[3]);
            }
        }
    }
}
