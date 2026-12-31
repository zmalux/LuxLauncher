//! Turns an installation into a modpack that other launchers open too.

use std::cell::RefCell;

use slint::{ComponentHandle, Model};

use super::{pick, rows, shell};
use crate::core::installation::Installation;
use crate::core::modpack;
use crate::{Dialog, Export, Main, PartRow, launcher, system};

thread_local! {
    static ITEM: RefCell<Option<Installation>> = const { RefCell::new(None) };
}

pub fn open(window: &Main, item: Installation) {
    let export = window.global::<Export>();
    export.set_name(item.name.as_str().into());
    export.set_version("1.0.0".into());
    export.set_summary("".into());
    export.set_parts(rows(modpack::parts(&item).into_iter().map(|x| PartRow { text: x.text().into(), chosen: x.usual, name: x.name.into() }).collect::<Vec<_>>()));
    ITEM.set(Some(item));
    shell::open_dialog(window, Dialog::Export);
}

pub fn begin(window: &Main) {
    let export = window.global::<Export>();
    export.on_toggle(|index| {
        let Some(window) = super::window() else { return };
        let parts = window.global::<Export>().get_parts();
        if let Some(mut part) = parts.row_data(index as usize) {
            part.chosen = !part.chosen;
            parts.set_row_data(index as usize, part);
        }
    });
    export.on_accept(|| {
        let (Some(window), Some(item)) = (super::window(), ITEM.with_borrow(Clone::clone)) else { return };
        let export = window.global::<Export>();
        let or = |typed: slint::SharedString, usual: &str| if typed.trim().is_empty() { usual.to_string() } else { typed.trim().to_string() };
        let (name, version, summary) = (or(export.get_name(), &item.name), or(export.get_version(), "1.0.0"), or(export.get_summary(), ""));
        let parts: Vec<String> = export.get_parts().iter().filter(|x| x.chosen).map(|x| x.name.into()).collect();
        shell::close_dialog(&window);
        pick(move || {
            let file: String = format!("{name} {version}.mrpack").chars().filter(|x| !x.is_control() && !r#"<>:"/\|?*"#.contains(*x)).collect();
            let Some(target) = system::pick_target("Salvar modpack", ("Modpack do Modrinth (*.mrpack)", &["mrpack"]), &file) else { return };
            launcher::run(move |job| {
                let (linked, inside) = modpack::save(&item, &name, &version, &summary, &parts, &target, job)?;
                let folder = target.parent().map(Into::into).unwrap_or(target);
                shell::offer(&format!("Modpack pronto: {linked} arquivos do Modrinth e {inside} guardados dentro dele."), false, "Abrir pasta", move || launcher::open(&folder));
                Ok(None)
            });
        });
    });
}
