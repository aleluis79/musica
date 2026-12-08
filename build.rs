//! Script de compilación.
//!
//! En Windows incrusta `assets/icon.ico` como ícono del ejecutable (aparece en
//! el Explorador de Windows y en la barra de tareas). En otros sistemas el
//! ícono de la ventana lo aplica eframe en tiempo de ejecución (ver `main.rs`),
//! por lo que aquí no hay nada que hacer.

fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        // Nombre del archivo tal como aparece en Propiedades → Detalles.
        res.set("ProductName", "Winamp Player");
        res.set("FileDescription", "Reproductor de música inspirado en Winamp");
        res.compile().expect("no se pudo incrustar el ícono en el .exe");
    }
}