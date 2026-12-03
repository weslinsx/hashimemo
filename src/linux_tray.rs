//! Bandeja no Linux via StatusNotifierItem (D-Bus), sem GTK.
use ksni::menu::StandardItem;

pub struct Tray {
    _handle: ksni::blocking::Handle<LinuxTray>,
}

#[derive(Clone, Debug, Default)]
pub struct LinuxTray;

impl Tray {
    pub fn spawn() -> Result<Self, ksni::Error> {
        let handle = ksni::blocking::TrayMethods::spawn(LinuxTray)?;
        Ok(Self { _handle: handle })
    }
}

fn icon() -> Vec<ksni::Icon> {
    let Ok(image) = image::load_from_memory(include_bytes!("../assets/tray.png")) else {
        return Vec::new();
    };
    let image = image.to_rgba8();
    let (width, height) = image.dimensions();
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        data.extend_from_slice(&[a, r, g, b]);
    }
    vec![ksni::Icon {
        width: width as i32,
        height: height as i32,
        data,
    }]
}

impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        "hashimemo".into()
    }

    fn title(&self) -> String {
        "HashiMemo".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        icon()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        crate::platform::request_toggle();
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Mostrar/ocultar".into(),
                activate: Box::new(|_| crate::platform::request_toggle()),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Sair".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|_| crate::platform::request_quit()),
                ..Default::default()
            }
            .into(),
        ]
    }
}
