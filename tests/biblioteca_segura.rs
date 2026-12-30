use sha2::{Digest, Sha256};
use std::{fs, path::Path, process};

#[test]
fn escanear_conserva_archivos_con_nombres_similares() {
    let root = std::env::temp_dir().join(format!("layer-biblioteca-{}", process::id()));
    fs::create_dir(&root).unwrap();
    let names = [
        "Copycat",
        "Cat",
        "Intro (1)",
        "Intro (2)",
        "Tema",
        "Tema live",
    ];
    for (i, name) in names.iter().enumerate() {
        fs::write(root.join(format!("{name}.mp3")), [i as u8]).unwrap();
    }
    let snapshot = |dir: &Path| {
        let mut files: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name(),
                    Sha256::digest(fs::read(entry.path()).unwrap()),
                )
            })
            .collect();
        files.sort();
        files
    };
    let before = snapshot(&root);
    std::env::set_var("LAYER_MUSIC_DIR", &root);
    assert_eq!(layer::list_songs().len(), names.len());
    assert_eq!(before, snapshot(&root));
}
