//! The few of WinUI's own interfaces that WinUI for Rust keeps to itself: reading styles
//! written in XAML, and adding them to the app's resources. See `skin`.

use windows_collections::IVector;
use windows_core::*;

/// A WinRT class that's only ever used through its one interface.
macro_rules! class {
    ($class:ident, $interface:ident, $name:literal) => {
        #[repr(transparent)]
        #[derive(Clone, Debug, Eq, PartialEq)]
        pub struct $class(IUnknown);
        windows_core::imp::interface_hierarchy!($class, IUnknown, IInspectable);
        impl RuntimeType for $class {
            const SIGNATURE: imp::ConstBuffer = imp::ConstBuffer::for_class::<Self, $interface>();
        }
        unsafe impl Interface for $class {
            type Vtable = <$interface as Interface>::Vtable;
            const IID: GUID = <$interface as Interface>::IID;
            const INSPECTABLE: bool = true;
        }
        impl RuntimeName for $class {
            const NAME: &'static str = $name;
        }
    };
}

type Getter =
    unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT;

imp::define_winrt_interface!(
    IApplication,
    IApplication_Vtbl,
    0x06a8f4e7_1146_55af_820d_ebd55643b021
);
#[repr(C)]
pub struct IApplication_Vtbl {
    pub base__: IInspectable_Vtbl,
    Resources: Getter,
}
class!(Application, IApplication, "Microsoft.UI.Xaml.Application");

imp::define_winrt_interface!(
    IApplicationStatics,
    IApplicationStatics_Vtbl,
    0x4e0d09f5_4358_512c_a987_503b52848e95
);
#[repr(C)]
pub struct IApplicationStatics_Vtbl {
    pub base__: IInspectable_Vtbl,
    Current: Getter,
}

imp::define_winrt_interface!(
    IResourceDictionary,
    IResourceDictionary_Vtbl,
    0x1b690975_a710_5783_a6e1_15836f6186c2
);
#[repr(C)]
pub struct IResourceDictionary_Vtbl {
    pub base__: IInspectable_Vtbl,
    Source: usize,
    SetSource: usize,
    MergedDictionaries: Getter,
}
class!(
    ResourceDictionary,
    IResourceDictionary,
    "Microsoft.UI.Xaml.ResourceDictionary"
);

imp::define_winrt_interface!(
    IXamlReader,
    IXamlReader_Vtbl,
    0x54ce54c8_38c6_50d9_ac98_4b03eddbde9f
);
#[repr(C)]
pub struct IXamlReader_Vtbl {
    pub base__: IInspectable_Vtbl,
}
class!(
    XamlReader,
    IXamlReader,
    "Microsoft.UI.Xaml.Markup.XamlReader"
);

imp::define_winrt_interface!(
    IXamlReaderStatics,
    IXamlReaderStatics_Vtbl,
    0x82a4cd9e_435e_5aeb_8c4f_300cece45cae
);
#[repr(C)]
pub struct IXamlReaderStatics_Vtbl {
    pub base__: IInspectable_Vtbl,
    Load: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
    ) -> HRESULT,
}

/// Calls a method of `this` that gives an object back.
unsafe fn get<T: Interface, R: Interface>(this: &T, f: Getter) -> Result<R> {
    unsafe {
        let mut out = core::ptr::null_mut();
        f(this.as_raw(), &mut out).ok()?;
        imp::from_abi(out)
    }
}

/// The dictionaries of resources that all of the app's controls look in, last one first.
pub fn dictionaries() -> Result<IVector<ResourceDictionary>> {
    static APP: imp::FactoryCache<Application, IApplicationStatics> = imp::FactoryCache::new();
    APP.call(|statics| unsafe {
        let app: Application = get(statics, statics.vtable().Current)?;
        let all: ResourceDictionary = get(&app, app.vtable().Resources)?;
        get(&all, all.vtable().MergedDictionaries)
    })
}

/// Reads a dictionary of resources written in XAML.
pub fn read(xaml: &str) -> Result<ResourceDictionary> {
    static READER: imp::FactoryCache<XamlReader, IXamlReaderStatics> = imp::FactoryCache::new();
    let text = HSTRING::from(xaml);
    READER.call(|statics| unsafe {
        let mut out = core::ptr::null_mut();
        (statics.vtable().Load)(statics.as_raw(), core::mem::transmute_copy(&text), &mut out)
            .ok()?;
        IInspectable::from_raw(out).cast()
    })
}
