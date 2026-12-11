# Matriks Verifikasi

Setiap kebutuhan dari dokumen project harus punya tes yang membuktikannya.
Status: `todo` / `partial` / `done`.

| ID | Modul | Kebutuhan | Tes / bukti | Status |
|----|-------|-----------|-------------|--------|
| M1-01 | M1 | Data kelembapan, suhu, pH, EC divalidasi | `m1_sensing::tests` | partial |
| M1-02 | M1 | Outlier ditandai `Bad` | `m1_sensing::tests::outlier_is_flagged_bad` | done |
| M1-03 | M1 | Kalibrasi dan rekalibrasi otomatis | - | todo |
| M2-01 | M2 | Perangkat tak dikenal ditolak | `m2_gateway::tests::unknown_device_is_rejected` | done |
| M2-02 | M2 | Buffering offline dan kirim ulang | - | todo |
| M2-03 | M2 | Autentikasi dan RBAC | - | todo |
| M3-01 | M3 | Ingest lalu query jendela waktu | `m3_platform::tests` | done |
| M3-02 | M3 | REST API dan dashboard | - | partial |
| M3-03 | M3 | Riwayat peringatan | `m3_platform::tests::alerts_are_stored` | done |
| M4-01 | M4 | Skor risiko waterlogging dan kekeringan | `m4_analytics::tests`, `analytics::anomaly::tests`, `integration_tests::scenario_critical_*` | done |
| M4-02 | M4 | Confidence berbobot kualitas (`Good`/`Suspect`) dan provenance deterministik pada hasil pipeline | `m4_analytics::tests::result_has_provenance_and_confidence`, `pipeline::tests::pipeline_is_deterministic_and_handles_unordered_timestamps`, `pipeline::tests::suspect_readings_lower_pipeline_confidence` | done |
| M4-03 | M4 | Deteksi anomali perubahan pH (turun *acid shock* & naik *alkaline shock*) dan EC | `analytics::anomaly::tests::sudden_ph_drop_is_acid_shock`, `analytics::anomaly::tests::sudden_ph_rise_is_alkaline_shock`, `high_ec_is_salinity_stress`, `integration_tests::scenario_chemical_anomaly_detects_acid_shock_and_salinity` | done |
| M4-04 | M4 | Mean murni menggunakan fold; input kosong, tunggal, negatif, pecahan, non-finite, overflow, dan input tidak berubah | `crates/m4_analytics/tests/analytics_tests.rs` | done |
| M4-05 | M4 | Varians sampel murni (n - 1) menggunakan fold; None jika n < 2 | `analytics_tests::variance_uses_sample_denominator`, `variance_requires_at_least_two_samples`, `dispersion_*` | done |
| M4-06 | M4 | Simpangan baku sampel sebagai akar varians; None jika n < 2 | `analytics_tests::standard_deviation_is_square_root_of_sample_variance`, `standard_deviation_requires_at_least_two_samples`, `dispersion_*` | done |
| M4-07 | M4 | Higher-order function SMA menghasilkan closure rata-rata jendela kronologis yang aligned | `analytics_tests::simple_moving_average_*` | done |
| M4-08 | M4 | Higher-order function EMA menghasilkan closure smoothing rekursif dengan alpha tervalidasi | `analytics_tests::exponential_moving_average_*` | done |
| M4-09 | M4 | Regresi linear laju pengeringan kelembapan dalam `%/jam` | `analytics_tests::drying_rate_regression_*` | done |
| M4-10 | M4 | Defisit air irigasi (L/m²) = (target - aktual)/100 × kedalaman akar (mm); tidak ada irigasi jika target tercapai; masukan di luar batas fisik ditolak | `decision::irrigation::tests::matches_spec_example_80_liters_192_minutes`, `no_irrigation_when_at_or_above_target`, `deeper_roots_need_more_water`, `rejects_physically_invalid_input` | done |
| M4-11 | M4 | Durasi irigasi dari volume dan debit emitter, dibulatkan ke atas; konfigurasi tidak valid ditolak | `decision::irrigation::tests::duration_rounds_up`, `rejects_invalid_config` | done |
| M4-12 | M4 | Ameliorasi: dolomit untuk pH di bawah minimum, belerang untuk pH di atas maksimum, dosis dari faktor penyangga tekstur, termasuk profil lahan gambut (`AmendmentConfig::peatland`) | `decision::amendment::tests::matches_spec_example_275_g_lime`, `lime_dose_scales_with_texture`, `alkaline_soil_gets_sulfur`, `no_action_inside_optimal_range`, `dose_grows_with_deviation`, `peatland_profile_matches_peat_ph_range` | done |
| M4-13 | M4 | Resep DSS gabungan: irigasi dari pembacaan terakhir, ameliorasi dari rata-rata pH, hanya pembacaan usable, disertai `confidence` berbobot kualitas dan `provenance` deterministik | `decision::tests::irrigation_follows_latest_reading_not_the_mean`, `ignores_bad_quality_readings`, `prescribes_both_actions_for_dry_acidic_soil`, `prescription_includes_confidence_and_deterministic_provenance`, `suspect_readings_lower_prescription_confidence` | done |
| M4-14 | M4 | Dashboard CLI/ASCII murni: nilai di layar hanya dari masukan, panel kelembapan, pH, EC, risiko, tren, anomali, rekomendasi | `presentation::tests::contract_every_displayed_value_comes_from_the_inputs`, `contract_same_inputs_give_identical_output`, `contract_render_code_has_no_clock_or_random_source`, `multi_param_view_shows_moisture_ph_and_ec_panels` | done |
| M4-15 | M4 | Skor SQI tampil di dashboard | `analytics::sqi::tests`, `presentation::tests::acidic_soil_dashboard_shows_lime`, `examples/dss_demo.rs` | done |
| M4-16 | M4 | Prakiraan kondisi tanah multi-horizon (+3j..+24j) berbasis EMA + regresi tren (termasuk `Parameter::Npk`), clamping fisik, peluruhan confidence, ETA ambang kritis, serta proyeksi SQI & risiko | `analytics::forecast::tests`, `analytics::forecast::tests::forecast_includes_npk_parameter`, `pipeline::tests::pipeline_processes_all_parameters_and_smooths_trends` | done |
| M5-01 | M5 | Rekomendasi khusus tanaman dan fase tumbuh | `m5_expert::tests` | partial |
| M5-02 | M5 | Rekomendasi dapat ditelusuri (aturan yang menyala) | `m5_expert::tests::fired_rules_are_recorded` | done |
| M5-03 | M5 | Dashboard pakar: tambah tanaman ke katalog, tolak id duplikat | `m5_expert::catalog::tests::add_plant_then_list_returns_it`, `add_plant_rejects_duplicate_id` | done |
| M5-04 | M5 | Dashboard pakar: filter petak berdasarkan nama tanaman yang ditanam | `m5_expert::catalog::tests::plots_by_plant_filters_by_assignment`, `assign_plot_requires_known_plant` | done |
| M5-05 | M5 | Dashboard pakar: tambah/ubah aturan perlakuan per tanaman dengan versi otomatis dan riwayat | `m5_expert::knowledge_base::tests::upsert_rule_assigns_incrementing_version` | done |
| M5-06 | M5 | Mesin evaluasi memakai aturan pakar spesifik tanaman/fase, jatuh ke aturan dasar bila tak ada yang cocok | `m5_expert::knowledge_base::tests::evaluator_uses_plant_specific_rule_when_condition_matches`, `evaluator_falls_back_when_no_rule_matches`, `evaluator_ignores_rule_for_different_growth_stage` | done |
| M5-07 | M5 | Dashboard pakar HTTP (tambah tanaman, tambah aturan, filter petak per tanaman) dapat dijalankan dan diuji end-to-end | `m5_expert::api::tests::*`, `cargo run -p m5_expert --example expert_dashboard` | done |
| M5-08 | M5 | Aturan pakar berbasis pH/EC bisa menyala dari deteksi anomali M4 (`AnalysisResult::anomalies`), bukan hanya dari `RiskScore` di `AnalysisResult::risks` | `m5_expert::tests::level_of_reads_ph_and_ec_from_anomalies_not_just_risks`, `m5_expert::knowledge_base::tests::evaluator_uses_ph_rule_triggered_by_m4_anomaly_not_risk_score` | done |
| M5-09 | M5 | Orchestrator (`apps/soil_server`) memasang `KnowledgeBaseRuleEvaluator` (bukan `BasicRuleEvaluator`), sehingga aturan pakar M5 benar-benar dipakai saat ada yang cocok, jatuh ke aturan dasar bila kosong | `apps/soil_server/tests/e2e.rs` (`provenance.source` tetap `m5.basic_rules` lewat jalur fallback saat `App::rules` kosong) | done |
| M6-01 | M6 | Plugin tidak kompatibel ditolak | `m6_plugin::tests::incompatible_plugin_is_rejected` | done |
| M6-02 | M6 | Enable/disable plugin | `m6_plugin::tests::disabled_plugin_is_hidden` | done |
| E2E-01 | Semua | Sensor -> validasi -> simpan -> analitik -> rekomendasi | `apps/soil_server/tests/e2e.rs` | done |

Unit test statistik Anggota 2: `cargo test --lib analytics::statistics`
(`src/analytics/statistics_tests.rs`). Integration test lama tetap dipertahankan.

Tambahkan baris baru setiap kali fitur ditambah. Kelompok mengisi baris modulnya sendiri.
