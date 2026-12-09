// Dashboard pakar M5: tambah tanaman, tambah aturan perlakuan, filter petak per tanaman.
// Vanilla JS murni, tanpa build step, agar bisa dilayani langsung dari axum.

const $ = (sel) => document.querySelector(sel);

function setStatus(el, message, ok) {
  el.textContent = message;
  el.className = "status " + (ok ? "ok" : "err");
}

async function api(path, options) {
  const res = await fetch(path, options);
  const body = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(body.error || `HTTP ${res.status}`);
  }
  return body;
}

function fillPlantSelect(select, plants, withPlaceholder) {
  const previous = select.value;
  select.innerHTML = "";
  if (withPlaceholder) {
    const opt = document.createElement("option");
    opt.value = "";
    opt.textContent = "(pilih tanaman)";
    select.appendChild(opt);
  }
  for (const plant of plants) {
    const opt = document.createElement("option");
    opt.value = plant.plant_id;
    opt.textContent = `${plant.display_name} (${plant.plant_id})`;
    select.appendChild(opt);
  }
  if (plants.some((p) => p.plant_id === previous)) {
    select.value = previous;
  }
}

async function loadPlants() {
  const plants = await api("/api/v1/plants");

  const tbody = $("#table-plants tbody");
  tbody.innerHTML = "";
  for (const plant of plants) {
    const row = document.createElement("tr");
    row.innerHTML = `
      <td>${plant.plant_id}</td>
      <td>${plant.display_name}</td>
      <td>${(plant.applicable_stages || []).join(", ") || "(semua)"}</td>
      <td>${plant.notes || ""}</td>
    `;
    tbody.appendChild(row);
  }

  fillPlantSelect($("#rule-plant-select"), plants, false);
  fillPlantSelect($("#assign-plant-select"), plants, false);
  fillPlantSelect($("#rules-plant-filter"), plants, true);
  fillPlantSelect($("#filter-plant-select"), plants, true);

  return plants;
}

async function loadRulesFor(plantId) {
  const tbody = $("#table-rules tbody");
  tbody.innerHTML = "";
  if (!plantId) return;

  const rules = await api(`/api/v1/rules?plant_id=${encodeURIComponent(plantId)}`);
  for (const rule of rules) {
    const row = document.createElement("tr");
    row.innerHTML = `
      <td>${rule.rule_id}</td>
      <td>${rule.version}</td>
      <td>${rule.stage || "(semua)"}</td>
      <td>${rule.condition.risk_kind} &ge; ${rule.condition.min_level}</td>
      <td>${rule.action}</td>
      <td>${rule.priority}</td>
    `;
    tbody.appendChild(row);
  }
}

async function loadPlotsFor(plantId) {
  const list = $("#list-plots");
  list.innerHTML = "";
  if (!plantId) return;

  const plots = await api(`/api/v1/plots?plant_id=${encodeURIComponent(plantId)}`);
  if (plots.length === 0) {
    const li = document.createElement("li");
    li.textContent = "Belum ada petak yang menanam tanaman ini.";
    list.appendChild(li);
    return;
  }
  for (const plotId of plots) {
    const li = document.createElement("li");
    li.textContent = plotId;
    list.appendChild(li);
  }
}

function setupPlantForm() {
  $("#form-plant").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const form = ev.target;
    const data = new FormData(form);
    const stages = Array.from(form.applicable_stages.selectedOptions).map((o) => o.value);

    try {
      await api("/api/v1/plants", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          plant_id: data.get("plant_id"),
          display_name: data.get("display_name"),
          applicable_stages: stages,
          notes: data.get("notes") || null,
        }),
      });
      setStatus($("#status-plant"), "Tanaman ditambahkan.", true);
      form.reset();
      await loadPlants();
    } catch (err) {
      setStatus($("#status-plant"), err.message, false);
    }
  });
}

function setupRuleForm() {
  $("#form-rule").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const form = ev.target;
    const data = new FormData(form);
    const stage = data.get("stage");

    try {
      const saved = await api("/api/v1/rules", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          rule_id: data.get("rule_id"),
          plant_id: data.get("plant_id"),
          stage: stage || null,
          risk_kind: data.get("risk_kind"),
          min_level: data.get("min_level"),
          action: data.get("action"),
          priority: data.get("priority"),
          rationale: data.get("rationale"),
        }),
      });
      setStatus(
        $("#status-rule"),
        `Aturan ${saved.rule_id} tersimpan sebagai ${saved.version}.`,
        true
      );
      form.reset();
      $("#rules-plant-filter").value = saved.plant_id;
      await loadRulesFor(saved.plant_id);
    } catch (err) {
      setStatus($("#status-rule"), err.message, false);
    }
  });

  $("#rules-plant-filter").addEventListener("change", (ev) => {
    loadRulesFor(ev.target.value);
  });
}

function setupAssignForm() {
  $("#form-assign").addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const form = ev.target;
    const data = new FormData(form);

    try {
      const assignment = await api("/api/v1/plots", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          plot_id: data.get("plot_id") || null,
          plant_id: data.get("plant_id"),
        }),
      });
      setStatus(
        $("#status-assign"),
        `Petak ${assignment.plot_id} ditandai menanam ${assignment.plant_id}.`,
        true
      );
      form.reset();
      $("#filter-plant-select").value = assignment.plant_id;
      await loadPlotsFor(assignment.plant_id);
    } catch (err) {
      setStatus($("#status-assign"), err.message, false);
    }
  });

  $("#filter-plant-select").addEventListener("change", (ev) => {
    loadPlotsFor(ev.target.value);
  });
}

function setupTabs() {
  const tabs = document.querySelectorAll(".tab");
  for (const tab of tabs) {
    tab.addEventListener("click", () => {
      for (const t of tabs) t.classList.remove("active");
      for (const v of document.querySelectorAll(".view")) v.classList.remove("active");
      tab.classList.add("active");
      document.getElementById(tab.dataset.view).classList.add("active");
    });
  }
}

async function main() {
  setupTabs();
  setupPlantForm();
  setupRuleForm();
  setupAssignForm();
  await loadPlants();
}

main();
