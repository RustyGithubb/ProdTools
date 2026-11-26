//! Rendu des pages PDF, dans un fil dédié (jamais sur le fil de l'interface).
//!
//! Windows : moteur PDF intégré au système (`Windows.Data.Pdf`), rien à installer ni à livrer.
//! Chaque page est rendue en PNG à la largeur demandée, dans un fichier temporaire, puis décodée.
//! Autres systèmes : la liseuse indique de passer par l'application par défaut.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, ColorImage};

/// Message du fil de rendu.
pub enum Msg {
    /// Document ouvert : taille (largeur, hauteur, en pixels logiques) de chaque page.
    Opened(Vec<[f32; 2]>),
    Page(u32, ColorImage),
    Error(String),
}

/// Document PDF ouvert dans le fil de rendu.
pub struct Doc {
    tx: Sender<(u32, u32)>,
    pub rx: Receiver<Msg>,
}

impl Doc {
    /// Ouvre `path` en arrière-plan ; la réponse arrive par `rx` (`Opened` ou `Error`).
    pub fn open(path: PathBuf, ctx: &egui::Context) -> Doc {
        let (tx, jobs) = channel::<(u32, u32)>();
        let (done, rx) = channel::<Msg>();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let send = |m: Msg| {
                let _ = done.send(m);
                ctx.request_repaint();
            };
            if let Err(e) = imp::run(&path, &jobs, &send) {
                send(Msg::Error(e));
            }
        });
        Doc { tx, rx }
    }

    /// Demande la page `index` (0 = première) rendue à `width` pixels de large.
    pub fn request(&self, index: u32, width: u32) {
        let _ = self.tx.send((index, width));
    }
}

#[cfg(windows)]
mod imp {
    use std::path::Path;
    use std::sync::mpsc::Receiver;

    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::{FileAccessMode, StorageFile};
    use windows::core::HSTRING;

    use super::Msg;

    fn err(e: windows::core::Error) -> String {
        format!("PDF illisible : {}", e.message())
    }

    /// Fichier Windows (`StorageFile`) d'un chemin ; Windows exige un chemin absolu.
    fn storage_file(path: &Path) -> Result<StorageFile, String> {
        let abs = std::path::absolute(path).map_err(|e| e.to_string())?;
        StorageFile::GetFileFromPathAsync(&HSTRING::from(abs.as_os_str())).and_then(|op| op.join()).map_err(err)
    }

    pub fn run(path: &Path, jobs: &Receiver<(u32, u32)>, send: &dyn Fn(Msg)) -> Result<(), String> {
        let doc = PdfDocument::LoadFromFileAsync(&storage_file(path)?).and_then(|op| op.join()).map_err(err)?;
        let n = doc.PageCount().map_err(err)?;
        let mut sizes = Vec::with_capacity(n as usize);
        for i in 0..n {
            let s = doc.GetPage(i).and_then(|p| p.Size()).map_err(err)?;
            sizes.push([s.Width, s.Height]);
        }
        send(Msg::Opened(sizes));
        // Fichier temporaire de rendu, propre à ce document (supprimé à la fin).
        let tmp = std::env::temp_dir().join(format!("prodtools_page_{}_{:p}.png", std::process::id(), jobs));
        for (index, width) in jobs {
            match render(&doc, index, width, &tmp) {
                Ok(img) => send(Msg::Page(index, img)),
                Err(e) => send(Msg::Error(e)),
            }
        }
        let _ = std::fs::remove_file(&tmp);
        Ok(())
    }

    /// Rend la page `index` en PNG (largeur `width`) dans `tmp`, puis la décode.
    fn render(doc: &PdfDocument, index: u32, width: u32, tmp: &Path) -> Result<eframe::egui::ColorImage, String> {
        let page = doc.GetPage(index).map_err(err)?;
        let opts = PdfPageRenderOptions::new().map_err(err)?;
        opts.SetDestinationWidth(width).map_err(err)?;
        std::fs::write(tmp, []).map_err(|e| e.to_string())?;
        let stream = storage_file(tmp)?.OpenAsync(FileAccessMode::ReadWrite).and_then(|op| op.join()).map_err(err)?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts).and_then(|op| op.join()).map_err(err)?;
        stream.FlushAsync().and_then(|op| op.join()).map_err(err)?;
        stream.Close().map_err(err)?;
        let bytes = std::fs::read(tmp).map_err(|e| e.to_string())?;
        crate::documents::decode(&bytes).ok_or_else(|| "Page PDF illisible.".to_string())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;
    use std::sync::mpsc::Receiver;

    use super::Msg;

    pub fn run(_path: &Path, _jobs: &Receiver<(u32, u32)>, _send: &dyn Fn(Msg)) -> Result<(), String> {
        Err("La liseuse PDF n'est disponible que sous Windows.".into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// PDF minimal d'une page A4 (rectangle noir), écrit à la main.
    fn tiny_pdf() -> Vec<u8> {
        let content = "0 0 0 rg 100 100 200 300 re f";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>".to_string(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
        for off in offsets {
            out.extend(format!("{off:010} 00000 n \n").bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).bytes());
        out
    }

    #[test]
    fn windows_renders_a_page() {
        let path = std::env::temp_dir().join("prodtools_test.pdf");
        std::fs::write(&path, tiny_pdf()).unwrap();
        let ctx = egui::Context::default();
        let doc = Doc::open(path.clone(), &ctx);
        let timeout = std::time::Duration::from_secs(20);
        match doc.rx.recv_timeout(timeout).unwrap() {
            // Taille en pixels logiques (96 ppp) : seules les proportions comptent.
            Msg::Opened(sizes) => assert!(sizes.len() == 1 && (sizes[0][0] / sizes[0][1] - 595.0 / 842.0).abs() < 0.01),
            Msg::Error(e) => panic!("{e}"),
            Msg::Page(..) => panic!("page inattendue"),
        }
        doc.request(0, 300);
        match doc.rx.recv_timeout(timeout).unwrap() {
            Msg::Page(0, img) => assert_eq!(img.size[0], 300),
            Msg::Error(e) => panic!("{e}"),
            _ => panic!("réponse inattendue"),
        }
        let _ = std::fs::remove_file(path);
    }
}
