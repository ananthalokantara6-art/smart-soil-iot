# Planning Module — Modul 5: Sistem Pakar Tanaman (`m5_expert`)

**Kelompok:** 5 · **Lead:** JUANRESQ · **Crate:** `crates/m5_expert` · **Trait kontrak:** `RuleEvaluator` (sebagai `Plugin`, `PluginKind::ExpertRules`)

Modul 5 menerjemahkan `AnalysisResult` (keluaran M4: skor risiko, anomali, tren) menjadi
`Recommendation` yang spesifik per tanaman dan fase tumbuh, selalu disertai penjelasan
(`explanation`), aturan yang menyala (`fired_rules`), dan `Provenance`/`Confidence`. Dokumen ini
melengkapi `README.md` crate dengan rencana fitur, termasuk tiga kebutuhan dashboard pakar yang
baru disepakati: **tambah rekomendasi perlakuan**, **tambah tanaman**, dan **filter tanaman yang
ditanam**.

## 1. Ruang Lingkup

| Bidang | Di Dalam Lingkup M5 | Di Luar Lingkup M5 |
|---|---|---|
| Aturan & inferensi | Mengevaluasi `AnalysisResult` menjadi `Recommendation` per `PlantId` + `GrowthStage`, dengan penjelasan dan `fired_rules` yang bisa ditelusuri. | Menghitung skor risiko/anomali/tren itu sendiri (*tugas M4*). |
| Basis pengetahuan tanaman | Menyimpan dan memversi aturan ambang per tanaman & fase tumbuh (katalog tanaman, aturan perlakuan). | Riset agronomi/biologi tanaman dari nol; itu masukan pakar, bukan dihitung modul. |
| Data & dashboard pakar | Menyimpan data domain tanaman/aturan (`PlantCatalog`, `RuleRepository`) **dan** menyajikan dashboard pakarnya sendiri (form tambah tanaman, form aturan, filter) lewat HTTP ringan (`src/api.rs`, `web/`), berdiri sendiri di port terpisah. | Dashboard time-series/sensor dan penyimpanan tahan-restart (*tugas M3*); menyatukan kedua dashboard jadi satu UI bila nanti diperlukan. |
| Integrasi | Didaftarkan ke orchestrator lewat M6 (`Plugin`/`PluginHost`). | Lifecycle registry plugin, kompatibilitas versi (*tugas M6*). |

## 2. Model Domain Saat Ini (`soil_contracts`)

Sudah tersedia dan dipakai M5 (lihat `crates/soil_contracts/src/{expert,ids,ports,plugin}.rs`):

- `PlantId(String)`, `GrowthStage` (`Seedling..Harvest`), `Priority` (`Low/Normal/Urgent`).
- `RuleRef { rule_id, rule_version }` — jejak aturan yang menyala.
- `Recommendation { plot_id, plant_id, stage, action, priority, confidence, explanation, fired_rules, provenance }`.
- Trait `RuleEvaluator::evaluate(plant, stage, analysis) -> Result<Recommendation>`, diimplementasikan `BasicRuleEvaluator` (`crates/m5_expert/src/lib.rs`) dengan dua aturan tetap: `R-WET-01` (waterlogging tinggi → drainase) dan `R-DRY-01` (kekeringan tinggi → irigasi), fallback `R-OK-01`.
- `PluginKind::PlantModule` sudah dideklarasikan di `soil_contracts` tapi belum dipakai — calon kind untuk katalog tanaman/aturan di bawah ini.

## 3. Daftar Fitur

### 3.1 Sudah ada
- Evaluasi aturan tetap (`BasicRuleEvaluator`) dari risiko waterlogging/kekeringan ke satu tindakan bertingkat prioritas.
- Penjelasan berbasis template dan `fired_rules` yang bisa diaudit.

### 3.2 Direncanakan — mesin & basis pengetahuan
- Ambang per tanaman dan per fase tumbuh (saat ini aturan generik, belum dibedakan per `PlantId`/`GrowthStage`).
- Mesin inferensi yang membaca aturan dari basis pengetahuan (bukan hardcode `if/else`) agar pakar bisa menambah aturan tanpa rebuild.
- Versi aturan (`rule_version`) naik otomatis saat pakar mengubah/menambah aturan, supaya rekomendasi lama tetap bisa ditelusuri ke versi aturan yang berlaku saat itu.

### 3.3 Direncanakan — Dashboard Pakar (fitur baru yang diminta)

| # | Fitur | Ringkasan |
|---|---|---|
| D1 | **Tambah data rekomendasi/perlakuan tanaman** | Form bagi pakar untuk membuat/mengubah aturan: pilih tanaman + fase tumbuh, kondisi pemicu (jenis & tingkat risiko dari `RiskKind`/`RiskLevel`), tindakan yang disarankan, prioritas, dan catatan rasional. Tersimpan sebagai `TreatmentRule` bervesi. |
| D2 | **Tambah tanaman** | Form bagi pakar untuk mendaftarkan tanaman baru ke katalog (`PlantId` + nama tampilan + daftar fase tumbuh yang relevan + ambang awal opsional), sehingga tanaman tersebut muncul sebagai pilihan saat membuat aturan (D1) dan saat memetakan petak (plot) ke tanaman. |
| D3 | **Filter nama tanaman yang ditanam** | Dashboard menampilkan daftar petak aktif, dapat difilter berdasarkan `PlantId`/nama tanaman yang sedang ditanam, untuk melihat rekomendasi terbaru dan riwayat aturan yang berlaku pada tanaman tersebut. |

Catatan tanggung jawab: rendering UI tetap di M3 (sesuai aturan arsitektur "Penyimpanan & UI milik
M3"), tetapi **data dan validasi domain** (katalog tanaman, aturan perlakuan, versi aturan) adalah
milik M5. M3 memanggil trait M5 lewat orchestrator, bukan mengimplementasikan logiknya sendiri.

## 4. Model Data Baru yang Diusulkan (butuh PR ke `soil_contracts`)

```rust
/// Entri katalog tanaman yang dikelola pakar (fitur D2).
pub struct PlantProfile {
    pub plant_id: PlantId,
    pub display_name: String,
    pub applicable_stages: Vec<GrowthStage>,
    pub notes: Option<String>,
}

/// Kondisi pemicu satu aturan perlakuan.
pub struct RuleCondition {
    pub risk_kind: RiskKind,
    pub min_level: RiskLevel,
}

/// Aturan perlakuan yang ditulis/diubah pakar lewat dashboard (fitur D1).
pub struct TreatmentRule {
    pub rule_id: String,
    pub plant_id: PlantId,
    pub stage: Option<GrowthStage>,   // None = berlaku semua fase
    pub condition: RuleCondition,
    pub action: String,
    pub priority: Priority,
    pub rationale: String,
    pub version: String,
    pub authored_by: UserId,
    pub updated_at: DateTime<Utc>,
}
```

Trait tambahan (diimplementasikan M5, dipanggil M3 untuk dashboard; sejalan dengan pola
`ReadingSource`/`AlertSink` yang sudah ada):

```rust
#[async_trait]
pub trait PlantCatalog: Send + Sync {
    async fn list_plants(&self) -> Result<Vec<PlantProfile>>;
    async fn add_plant(&self, profile: PlantProfile) -> Result<()>;
    /// Menandai petak sebagai sedang menanam suatu tanaman.
    async fn assign_plot(&self, plot_id: PlotId, plant_id: PlantId) -> Result<()>;
    /// Dukungan fitur D3: filter petak aktif berdasarkan nama/PlantId tanaman.
    async fn plots_by_plant(&self, plant_id: &PlantId) -> Result<Vec<PlotId>>;
}

#[async_trait]
pub trait RuleRepository: Send + Sync {
    async fn list_rules(&self, plant_id: &PlantId) -> Result<Vec<TreatmentRule>>;
    async fn upsert_rule(&self, rule: TreatmentRule) -> Result<()>;
}
```

M5 memiliki penuh pemetaan petak → tanaman lewat `assign_plot`/`plots_by_plant` (diimplementasikan
di `catalog::InMemoryPlantCatalog`), sehingga M3 tidak perlu menyimpan salinan metadata tanaman
sendiri. Trait ini sudah diekspos lewat `src/api.rs` (dashboard pakar M5 sendiri) dan tersedia
untuk dipanggil orchestrator/M3 jika kedua dashboard digabung nanti. Penyimpanan saat ini
in-memory; menjadikannya tahan restart (database) tetap opsi di kemudian hari, lihat Risiko §7.

## 5. Antarmuka (Trait)

| Trait | Status | Diimplementasikan | Dipanggil oleh |
|---|---|---|---|
| `RuleEvaluator` | Ada | M5 (`BasicRuleEvaluator` / `KnowledgeBaseRuleEvaluator`, sebagai `Plugin`) | orchestrator (via M6) |
| `PlantCatalog` | Ada (`catalog::InMemoryPlantCatalog`) | M5 | `src/api.rs` (dashboard pakar M5); M3/orchestrator bila diintegrasikan |
| `RuleRepository` | Ada (`knowledge_base::InMemoryRuleRepository`) | M5 | `src/api.rs` (dashboard pakar M5); M3/orchestrator bila diintegrasikan |

Perubahan kontrak wajib lewat PR ke `crates/soil_contracts` dan review lead, sesuai
`docs/module-contracts.md`.

## 6. Rencana Pengujian

- **Unit (ada):** `BasicRuleEvaluator` — waterlogging kritis → aksi drainase + `Priority::Urgent`
  (`wet_soil_recommends_drainage`); `fired_rules` dan `confidence` tercatat benar
  (`fired_rules_are_recorded`).
- **Unit (direncanakan):**
  - Aturan dipilih berdasarkan `plant_id` + `stage` yang cocok, bukan generik untuk semua tanaman.
  - `upsert_rule` menaikkan `version` dan tidak menghapus riwayat aturan versi lama.
  - `add_plant` menolak `PlantId` duplikat; `plots_by_plant` mengembalikan himpunan kosong untuk
    tanaman tanpa petak aktif.
- **Integrasi:** skenario pakar menambah tanaman baru (D2) → menulis aturan untuk tanaman itu (D1)
  → `evaluate()` memakai aturan baru tersebut, bukan fallback `R-OK-01`.
- **E2E:** tambahan pada `apps/soil_server/tests/e2e.rs` agar jalur penuh (sensor → … → M5) tetap
  hijau setelah mesin aturan berubah dari hardcode ke basis pengetahuan.
- Catat status di `docs/verification-matrix.md` (baris `M5-xx`) setiap fitur baru selesai.

## 7. Risiko & Mitigasi

| Risiko | Mitigasi |
|---|---|
| Pakar menulis aturan yang saling bertentangan (dua aturan menyala, aksi berlawanan). | Mesin inferensi perlu urutan prioritas/`Priority` eksplisit untuk tie-break; uji kasus konflik sebelum dirilis. |
| Dashboard pakar M5 dan dashboard M3 berdiri sendiri-sendiri (dua server, dua port) selama belum diintegrasikan. | Dapat diterima untuk demo/kelompok lead M5; sebelum produksi, sepakati dengan lead M3 apakah digabung jadi satu proses (mount `m5_expert::api::router` di `apps/soil_server` bersama router M3) atau tetap dua layanan terpisah di belakang reverse proxy. |
| Perubahan aturan oleh pakar tidak tercatat sehingga rekomendasi lama tak bisa ditelusuri. | Setiap `upsert_rule` wajib menaikkan `version` dan menyimpan `authored_by` + `updated_at`; `Recommendation.fired_rules` tetap merujuk versi aturan saat evaluasi, bukan versi terbaru. |
| Aturan generik (bukan per-tanaman) masih jadi fallback jika data pakar kosong. | `R-OK-01` dipertahankan sebagai default aman saat katalog/aturan tanaman belum diisi pakar. |

## 8. Status

- Aturan tetap (`BasicRuleEvaluator`) berjalan end-to-end — `M5-01`/`M5-02`.
- Kontrak `PlantCatalog` dan `RuleRepository` (§4) sudah ditambahkan ke `soil_contracts`
  (`src/expert.rs`, `src/ports.rs`), termasuk tipe `PlantProfile`, `RuleCondition`, `TreatmentRule`.
- Sisi `m5_expert` sudah mengimplementasikan keduanya secara in-memory:
  - `catalog::InMemoryPlantCatalog` — fitur D2 (tambah tanaman) dan D3 (filter petak berdasarkan
    tanaman yang ditanam, lewat `assign_plot` + `plots_by_plant`). `M5-03`/`M5-04`.
  - `knowledge_base::InMemoryRuleRepository` — fitur D1 (tambah/ubah aturan perlakuan), versi
    otomatis (`v1`, `v2`, ...) dan riwayat lengkap lewat `history_of`. `M5-05`.
  - `knowledge_base::KnowledgeBaseRuleEvaluator` — `RuleEvaluator` yang memilih aturan pakar paling
    relevan (cocok tanaman, fase, dan ambang risiko; prioritas tertinggi menang), jatuh ke
    `BasicRuleEvaluator` bila belum ada aturan yang cocok. `M5-06`.
- **Dashboard pakar sudah ada dan bisa dijalankan**: `src/api.rs` (router axum) + `web/`
  (HTML/CSS/JS statis) menyajikan ketiga fitur D1-D3 lewat UI nyata, bukan cuma trait. Jalankan
  `cargo run -p m5_expert --example expert_dashboard` lalu buka `http://127.0.0.1:3001`. `M5-07`.
- Yang belum: penyimpanan persisten (saat ini in-memory, hilang saat proses restart), penyatuan
  dashboard M5 ke dalam `apps/soil_server`/dashboard M3 bila tim memutuskan satu UI saja, autentikasi
  pakar (saat ini `authored_by` dibuat anonim bila tak diisi), dan resolusi konflik antar-aturan
  yang lebih canggih dari sekadar `Priority` tertinggi (lihat Risiko §7).
- **Orchestrator sudah memasang `KnowledgeBaseRuleEvaluator`** (bukan lagi `BasicRuleEvaluator`)
  lewat `App::rules: Arc<InMemoryRuleRepository>` di `apps/soil_server/src/lib.rs`. Selama
  `App::rules` kosong, perilaku identik dengan sebelumnya (jatuh ke aturan dasar M5, lihat
  `apps/soil_server/tests/e2e.rs`); begitu diisi (lewat dashboard pakar atau langsung lewat
  `App::rules.upsert_rule`), rekomendasi `App::assess()` ikut aturan pakar yang cocok. `M5-09`.
- **`level_of` membaca dua sumber keluaran M4**: `AnalysisResult::risks` (untuk Waterlogging/
  Dryness, yang sudah dihitung M4) dan `AnalysisResult::anomalies` (untuk PhShift/EcAnomaly,
  lewat `detect_acid_shock`/`detect_salinity_stress` M4) sehingga pakar bisa menulis aturan
  berbasis pH/EC walau M4 belum pernah mengisi `RiskScore` untuk kind tersebut. `M5-08`.
