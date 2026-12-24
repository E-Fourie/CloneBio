//! The workbench as the host of the tool panes (Primers, Protein, Transfer, BLAST): what the JS `api` object gave them.
use super::{model::{feature_id, Info, Model}, Request};
use crate::views::tools::PaneHost;
use clonebio_core::formats::{Doc, Feature};
use serde_json::Value;

pub struct WbHost<'a> {
    pub model: &'a mut Model,
    pub requests: &'a mut Vec<Request>,
    pub others: &'a [(u64, String, Doc)],
    pub conditions: &'a Value,
    pub email: &'a str,
}

impl PaneHost for WbHost<'_> {
    fn doc(&self) -> &Doc { &self.model.doc }
    fn selection(&self) -> Option<(usize, usize)> { self.model.selection.map(|(a, b)| (a.max(0) as usize, b.max(0) as usize)) }
    fn select(&mut self, from: usize, to: usize) { self.model.select(Some((from as i64, to as i64)), Info::default()); }
    fn add_features(&mut self, features: Vec<Feature>) { self.model.add_features(features, "Changed annotations"); }
    fn remove_feature(&mut self, id: &Value) { if let Some(i) = id.as_i64() { self.model.delete_feature(i); } }
    fn replace_feature(&mut self, id: &Value, features: Vec<Feature>) {
        let mut doc = self.model.doc.clone();
        let want = id.as_i64();
        doc.features.retain(|f| Some(feature_id(f)) != want);
        let mut max = doc.features.iter().map(feature_id).max().unwrap_or(0);
        for mut f in features { max += 1; f.id = Some(Value::from(max)); if f.color.as_deref().is_none_or(str::is_empty) { f.color = Some(clonebio_core::formats::color_for_type(&f.r#type).to_string()); } doc.features.push(f); }
        self.model.commit(doc, "Changed annotations");
    }
    fn open_doc(&mut self, doc: Doc) { self.requests.push(Request::OpenDoc(doc)); }
    fn show_structure(&mut self, doc: Doc) { self.requests.push(Request::ShowStructure(doc)); }
    fn send_sizes(&mut self, label: String, sizes: Vec<f64>) { self.requests.push(Request::SendSizes { label, sizes }); }
    fn notify(&mut self, text: &str) { self.model.notify(text, true); }
    fn sequences(&self) -> Vec<(u64, String, Doc)> { self.others.to_vec() }
    fn conditions(&self) -> Value { self.conditions.clone() }
    fn email(&self) -> String { self.email.to_string() }
    fn record_run(&mut self, run: Value, quiet: bool) -> bool { self.requests.push(Request::RecordRun { run, quiet }); true }
}
