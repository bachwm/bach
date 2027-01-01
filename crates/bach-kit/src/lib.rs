pub mod hands;
pub mod keyboard;
pub mod keys;
pub mod look;
pub mod window;

#[macro_export]
macro_rules! hears {
    ($program:ty, $object:ty, $data:ty, $heard:expr) => {
        impl ::wayland_client::Dispatch<$object, $data> for $program {
            fn event(
                program: &mut Self,
                object: &$object,
                event: <$object as ::wayland_client::Proxy>::Event,
                data: &$data,
                _: &::wayland_client::Connection,
                handle: &::wayland_client::QueueHandle<Self>,
            ) {
                let heard: fn(
                    &mut Self,
                    &$object,
                    <$object as ::wayland_client::Proxy>::Event,
                    &$data,
                    &::wayland_client::QueueHandle<Self>,
                ) = $heard;
                heard(program, object, event, data, handle);
            }
        }
    };
}
