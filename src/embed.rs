//! Local semantic model (model2vec potion-base-8M, MIT). Loaded off the UI thread.
use model2vec_rs::model::StaticModel;
use std::path::PathBuf;

pub fn model_dir_candidates(data_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("QUICKT_MODEL") {
        v.push(PathBuf::from(p));
    }
    v.push(data_dir.join("model"));
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        v.push(dir.join("model"));
        v.push(dir.join("../share/quickt/model"));
        v.push(dir.join("../../assets/model"));
    }
    // Dev/test only: keeps the build machine's checkout path out of release binaries.
    #[cfg(any(test, debug_assertions))]
    v.push(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/model"
    )));
    v
}

pub struct Embedder {
    model: StaticModel,
}

impl Embedder {
    pub fn load(data_dir: &std::path::Path) -> Result<Embedder, String> {
        for dir in model_dir_candidates(data_dir) {
            if dir.join("model.safetensors").exists() {
                return StaticModel::from_pretrained(&dir, None, Some(true), None)
                    // int8 rows: ~4x smaller in RAM, same ranking quality (see kb::tests::semantic_quality).
                    .map(|model| Embedder {
                        model: model.quantize_int8(),
                    })
                    .map_err(|e| format!("model load failed: {e}"));
            }
        }
        Err("semantic model not found (keyword search still works)".into())
    }

    pub fn encode(&self, text: &str) -> Vec<f32> {
        let mut v = self.model.encode_single(text);
        crate::kb::normalize(&mut v);
        v
    }

    pub fn encode_many(&self, texts: &[String]) -> Vec<Vec<f32>> {
        let mut out = self.model.encode(texts);
        for v in out.iter_mut() {
            crate::kb::normalize(v);
        }
        out
    }
}
