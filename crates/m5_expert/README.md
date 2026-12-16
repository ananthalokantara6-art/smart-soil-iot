# m5_expert

**M5 - Sistem pakar khusus tanaman**. Milik kelompok 5.

Trait yang diimplementasikan: `RuleEvaluator` (sebagai `Plugin`), `PlantCatalog`, `RuleRepository`.

Rencana lengkap: [`docs/modules/m5-expert.md`](../../docs/modules/m5-expert.md).

## Struktur

- `rules/basic_rules.json` — **aturan dasar** (R-WET-01, R-DRY-01, dan aturan default R-OK-01).
  Aturan disimpan sebagai data, bukan `if/else` di kode: untuk menambah/mengubah aturan dasar,
  cukup edit file ini lalu jalankan ulang server. File dibaca **sekali** saat pertama dipakai.
  Pakai file lain dengan variabel lingkungan `M5_BASIC_RULES=/path/ke/basic_rules.json`.
- `src/lib.rs` — `BasicRuleEvaluator`: membaca `basic_rules.json` dan memilih aturan pertama yang
  menyala (fungsi murni `recommend`, tanpa mutasi). Dipakai sebagai fallback aturan pakar.
- `src/catalog.rs` — `InMemoryPlantCatalog`: implementasi `PlantCatalog` di memori (tes/demo).
- `src/knowledge_base/repository.rs` — `InMemoryRuleRepository`: implementasi `RuleRepository`
  di memori (tes/demo), versi otomatis `v1`/`v2`/... dengan riwayat.
- `src/knowledge_base/evaluator.rs` — `KnowledgeBaseRuleEvaluator`: memilih aturan pakar yang
  cocok (`select_matching_rule`), jatuh ke `BasicRuleEvaluator` bila tak ada yang cocok.
- `src/api/` + `web/` — dashboard pakar lewat HTTP (axum): tambah tanaman, tambah/ubah aturan
  perlakuan, filter petak berdasarkan tanaman yang ditanam.

## Input dari M4

M5 hanya membaca `AnalysisResult::risks` (`RiskScore` per `RiskKind`) yang dihasilkan M4.
M5 **tidak** mendeteksi anomali sendiri; risiko pH (`PhShift`) dan EC (`EcAnomaly`) juga
diambil dari `risks` keluaran M4.

## Penyimpanan

Dashboard pakar dijalankan lewat server utama:

```bash
cargo run -p soil_server
```

Dashboard pakar tersedia di bawah `/expert` (mis. `http://localhost:3000/expert`), dengan API
`GET/POST /expert/api/v1/plants`, `/expert/api/v1/plots`, `/expert/api/v1/rules`, dan
`GET /expert/api/v1/recommendations`.

Di server utama, katalog tanaman dan aturan pakar disimpan di **database Supabase (PostgreSQL)**
lewat `OrmPlatform` M3, yang mengimplementasikan trait `PlantCatalog` dan `RuleRepository`.
Isi `DATABASE_URL` dengan connection string Supabase (jangan di-commit ke git). Data tanaman dan
aturan diisi pakar lewat dashboard, bukan ditulis di kode.

`InMemoryPlantCatalog` dan `InMemoryRuleRepository` hanya untuk tes dan demo.

## Aturan

- Hanya bergantung pada `soil_contracts` (jangan import crate modul lain).
- Tiap fitur harus punya tes dan dicatat di `docs/verification-matrix.md`.
- Perubahan kontrak: ajukan PR ke `crates/soil_contracts`, review oleh lead.
- Rencana modul: `docs/modules/`.

## Menjalankan tes

```bash
cargo test -p m5_expert
```
