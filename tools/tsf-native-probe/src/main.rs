use windows::core::{implement, GUID, Interface};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::TextServices::{CLSID_TF_ThreadMgr, ITfKeystrokeMgr, ITfTextInputProcessorEx, ITfThreadMgr, CLSID_TF_InputProcessorProfiles, ITfKeyEventSink, ITfKeyEventSink_Impl, ITfInputProcessorProfileMgr};
use windows::Win32::Foundation::BOOL;
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;

#[implement(ITfKeyEventSink)]
struct Dummy;
impl ITfKeyEventSink_Impl for Dummy_Impl {
    fn OnSetFocus(&self, _f: BOOL) -> windows::core::Result<()> { println!("Dummy.OnSetFocus"); Ok(()) }
    fn OnTestKeyDown(&self, _: Option<&windows::Win32::UI::TextServices::ITfContext>, _: windows::Win32::Foundation::WPARAM, _: windows::Win32::Foundation::LPARAM) -> windows::core::Result<BOOL> { Ok(BOOL(0)) }
    fn OnTestKeyUp(&self, _: Option<&windows::Win32::UI::TextServices::ITfContext>, _: windows::Win32::Foundation::WPARAM, _: windows::Win32::Foundation::LPARAM) -> windows::core::Result<BOOL> { Ok(BOOL(0)) }
    fn OnKeyDown(&self, _: Option<&windows::Win32::UI::TextServices::ITfContext>, _: windows::Win32::Foundation::WPARAM, _: windows::Win32::Foundation::LPARAM) -> windows::core::Result<BOOL> { Ok(BOOL(0)) }
    fn OnKeyUp(&self, _: Option<&windows::Win32::UI::TextServices::ITfContext>, _: windows::Win32::Foundation::WPARAM, _: windows::Win32::Foundation::LPARAM) -> windows::core::Result<BOOL> { Ok(BOOL(0)) }
    fn OnPreservedKey(&self, _: Option<&windows::Win32::UI::TextServices::ITfContext>, _: *const GUID) -> windows::core::Result<BOOL> { Ok(BOOL(0)) }
}

fn main() {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        println!("CoInitializeEx: {hr:?}");
        let tm: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).expect("thread mgr");
        let tid = tm.Activate().expect("activate");
        println!("tid={tid}");
        let km: ITfKeystrokeMgr = tm.cast().expect("keystroke mgr");
        println!("keystroke mgr ptr={:?} foreground={:?}", km.as_raw(), km.GetForeground());
        let dummy: ITfKeyEventSink = Dummy.into();
        println!("dummy {:?}: advise = {:?}", dummy.as_raw(), km.AdviseKeyEventSink(tid, &dummy, BOOL(0)));
        let _ = km.UnadviseKeyEventSink(tid);
        let mgr: windows::core::Result<ITfInputProcessorProfileMgr> = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER);
        let profile = GUID::from_u128(0xd1c6b52e_9c4a_4d77_8f0d_9c4e7a2b1f63);
        let our_clsid = GUID::from_u128(0x8e4b1f3a_2d76_4c9b_a7e1_5f0c3d8b6a21);
        if let Ok(mgr) = mgr {
            let desc: Vec<u16> = "Imee Local Probe".encode_utf16().collect();
            let icon: Vec<u16> = "C:\\Windows\\System32\\shell32.dll".encode_utf16().collect();
            println!("RegisterProfile(LOCALTHREAD|LOCALPROCESS) = {:?}", mgr.RegisterProfile(&our_clsid, 0x0804, &profile, &desc, &icon, 43, HKL(std::ptr::null_mut()), 0, BOOL(1), 4 | 8));
            println!("ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR) = {:?}", mgr.ActivateProfile(1, 0x0804, &our_clsid, &profile, HKL(std::ptr::null_mut()), 0));
            println!("ActivateProfile(KEYBOARDLAYOUT) = {:?}", mgr.ActivateProfile(2, 0x0804, &our_clsid, &profile, HKL(std::ptr::null_mut()), 0));
        }
        println!("after profile activation dummy advise = {:?}", km.AdviseKeyEventSink(tid, &dummy, BOOL(0)));
        let _ = km.UnadviseKeyEventSink(tid);
        let clsid = GUID::from_u128(0x8e4b1f3a_2d76_4c9b_a7e1_5f0c3d8b6a21);
        let unknown: windows::core::IUnknown = match CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER) {
            Ok(u) => u,
            Err(e) => { println!("CoCreateInstance imee failed {e}"); return; }
        };
        println!("imee object created {unknown:?}");
        let service: Result<ITfTextInputProcessorEx, _> = unknown.cast();
        match service {
            Ok(s) => {
                println!("ActivateEx result={:?}", s.ActivateEx(&tm, tid, 0));
                println!("ActivateEx again={:?}", s.ActivateEx(&tm, tid, 0));
            }
            Err(e) => println!("cast failed {e}"),
        }
        let _ = CoCreateInstance::<_, ITfThreadMgr>(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER);
        let _ = tm.Deactivate();
    }
}
