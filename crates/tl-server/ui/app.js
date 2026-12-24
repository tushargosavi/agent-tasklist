(() => {
  const STORAGE_TOKEN = "tl_api_token";
  const STORAGE_PROJECT = "tl_project";
  const STORAGE_VIEW = "tl_view";
  const STORAGE_AUTHOR = "tl_author";

  const STATES = [
    "open",
    "processing",
    "review",
    "blocked",
    "deferred",
    "done",
    "closed",
    "cancelled",
  ];
  const STATE_ORDER = Object.fromEntries(STATES.map((s, i) => [s, i]));

  const state = {
    token: localStorage.getItem(STORAGE_TOKEN) || "",
    projects: [],
    projectId: localStorage.getItem(STORAGE_PROJECT) || "",
    issues: [],
    graph: null,
    view: ["board", "table", "graph"].includes(localStorage.getItem(STORAGE_VIEW))
      ? localStorage.getItem(STORAGE_VIEW)
      : "board",
    sortKey: "priority",
    sortDir: "asc",
    filters: {
      q: "",
      state: "",
      priority: "",
      issue_type: "",
      tag: "",
      assignee: "",
      unassigned: false,
      pr_id: "",
      session_id: "",
      machine_name: "",
      meta: "",
    },
  };

  // Elements
  const statusEl = document.getElementById("server-status");
  const projectSelect = document.getElementById("project-select");
  const btnViewBoard = document.getElementById("btn-view-board");
  const btnViewTable = document.getElementById("btn-view-table");
  const btnViewGraph = document.getElementById("btn-view-graph");
  const btnRefresh = document.getElementById("btn-refresh");
  const btnAuth = document.getElementById("btn-auth");
  const btnNewIssue = document.getElementById("btn-new-issue");
  const createDialog = document.getElementById("create-dialog");
  const createForm = document.getElementById("create-form");
  const createClose = document.getElementById("create-close");
  const createCancel = document.getElementById("create-cancel");
  const createError = document.getElementById("create-error");
  const bannerEl = document.getElementById("banner");
  const issueCountEl = document.getElementById("issue-count");
  const boardView = document.getElementById("board-view");
  const tableView = document.getElementById("table-view");
  const tableBody = document.getElementById("table-body");
  const graphView = document.getElementById("graph-view");
  const graphCanvas = document.getElementById("graph-canvas");
  const emptyStateEl = document.getElementById("empty-state");

  const authDialog = document.getElementById("auth-dialog");
  const authForm = document.getElementById("auth-form");
  const authInput = document.getElementById("auth-token-input");
  const authError = document.getElementById("auth-error");
  const authClear = document.getElementById("auth-clear");
  const authClose = document.getElementById("auth-close");

  const filterInputs = {
    q: document.getElementById("filter-q"),
    state: document.getElementById("filter-state"),
    priority: document.getElementById("filter-priority"),
    issue_type: document.getElementById("filter-type"),
    tag: document.getElementById("filter-tag"),
    assignee: document.getElementById("filter-assignee"),
    unassigned: document.getElementById("filter-unassigned"),
    pr_id: document.getElementById("filter-pr"),
    session_id: document.getElementById("filter-session"),
    machine_name: document.getElementById("filter-machine"),
    meta: document.getElementById("filter-meta"),
  };
  const activeFiltersEl = document.getElementById("active-filters");
  let filterDebounceTimer = null;

  const issueDrawer = document.getElementById("issue-drawer");
  const drawerBadges = document.getElementById("drawer-badges");
  const drawerTitle = document.getElementById("drawer-title");
  const drawerContent = document.getElementById("drawer-content");
  const drawerClose = document.getElementById("drawer-close");

  function el(tag, attrs = {}, ...children) {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v === null || v === undefined || v === false) continue;
      if (k === "class") node.className = v;
      else if (k.startsWith("on") && typeof v === "function") {
        node.addEventListener(k.slice(2).toLowerCase(), v);
      } else {
        node.setAttribute(k, String(v));
      }
    }
    for (const child of children.flat()) {
      if (child === null || child === undefined || child === false) continue;
      node.append(typeof child === "string" ? document.createTextNode(child) : child);
    }
    return node;
  }

  function showBanner(msg) {
    if (!msg) {
      bannerEl.classList.add("hidden");
      bannerEl.textContent = "";
    } else {
      bannerEl.textContent = msg;
      bannerEl.classList.remove("hidden");
    }
  }

  function openAuthModal(errMsg = "") {
    authInput.value = state.token;
    if (errMsg) {
      authError.textContent = errMsg;
      authError.classList.remove("hidden");
    } else {
      authError.classList.add("hidden");
      authError.textContent = "";
    }
    if (!authDialog.open) {
      authDialog.showModal();
    }
    authInput.focus();
  }

  async function apiFetch(path, options = {}) {
    if (!state.token) {
      openAuthModal("Please enter your API token to continue.");
      throw new Error("Missing API token");
    }
    const headers = {
      Authorization: `Bearer ${state.token}`,
      ...(options.headers || {}),
    };
    let body = options.body;
    if (body !== undefined && typeof body !== "string") {
      headers["Content-Type"] = "application/json";
      body = JSON.stringify(body);
    }
    const resp = await fetch(`/api/v1${path}`, {
      method: options.method || "GET",
      headers,
      body,
    });
    if (resp.status === 401) {
      openAuthModal("Invalid or expired API token (401 Unauthorized).");
      throw new Error("Unauthorized");
    }
    if (!resp.ok) {
      const text = await resp.text();
      throw new Error(`HTTP ${resp.status}: ${text}`);
    }
    if (resp.status === 204) return null;
    return resp.json();
  }

  function parseKvString(raw) {
    const out = {};
    for (const part of (raw || "").split(",")) {
      const trimmed = part.trim();
      if (!trimmed) continue;
      const idx = trimmed.indexOf("=");
      if (idx <= 0) {
        throw new Error(`Invalid metadata '${trimmed}': expected key=value`);
      }
      out[trimmed.slice(0, idx).trim()] = trimmed.slice(idx + 1).trim();
    }
    return out;
  }

  function getAuthor() {
    let author = localStorage.getItem(STORAGE_AUTHOR) || "";
    if (!author) {
      author = window.prompt("Enter your author / agent name:", "web-user") || "";
      author = author.trim();
      if (author) localStorage.setItem(STORAGE_AUTHOR, author);
    }
    return author;
  }

  async function checkHealth() {
    try {
      const resp = await fetch("/health");
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();
      statusEl.textContent = `Connected (v${data.version})`;
      statusEl.className = "status ok";
    } catch (err) {
      statusEl.textContent = `Disconnected`;
      statusEl.className = "status err";
    }
  }

  async function loadProjects() {
    showBanner("");
    const projects = await apiFetch("/projects");
    state.projects = projects;

    projectSelect.innerHTML = "";
    if (projects.length === 0) {
      projectSelect.append(el("option", { value: "" }, "No projects"));
      projectSelect.disabled = true;
      state.projectId = "";
      state.issues = [];
      render();
      return;
    }

    projectSelect.disabled = false;
    for (const p of projects) {
      projectSelect.append(el("option", { value: p.id }, `${p.name} (${p.id})`));
    }

    const exists = projects.some((p) => p.id === state.projectId);
    state.projectId = exists ? state.projectId : projects[0].id;
    projectSelect.value = state.projectId;
    localStorage.setItem(STORAGE_PROJECT, state.projectId);

    await loadIssues();
    connectEventStream();
  }

  function buildIssuesQuery() {
    const f = state.filters;
    const qs = new URLSearchParams({ limit: "500" });
    if (f.state) {
      qs.set("state", f.state);
    } else {
      qs.set("include_closed", "true");
    }
    if (f.q.trim()) qs.set("q", f.q.trim());
    if (f.priority !== "") qs.set("priority", f.priority);
    if (f.issue_type.trim()) qs.set("issue_type", f.issue_type.trim());
    if (f.tag.trim()) qs.set("tag", f.tag.trim());
    if (f.unassigned) {
      qs.set("unassigned", "true");
    } else if (f.assignee.trim()) {
      qs.set("assignee", f.assignee.trim());
    }
    if (f.pr_id.trim()) qs.set("pr_id", f.pr_id.trim());
    if (f.session_id.trim()) qs.set("session_id", f.session_id.trim());
    if (f.machine_name.trim()) qs.set("machine_name", f.machine_name.trim());
    if (f.meta.trim()) qs.set("meta", f.meta.trim());
    return qs;
  }

  function renderFilterChips() {
    activeFiltersEl.innerHTML = "";
    const f = state.filters;
    const chips = [];
    const addChip = (label, clearFn) => chips.push({ label, clearFn });

    if (f.q.trim()) addChip(`q="${f.q.trim()}"`, () => { f.q = ""; filterInputs.q.value = ""; });
    if (f.state) addChip(`state=${f.state}`, () => { f.state = ""; filterInputs.state.value = ""; });
    if (f.priority !== "") addChip(`priority=P${f.priority}`, () => { f.priority = ""; filterInputs.priority.value = ""; });
    if (f.issue_type.trim()) addChip(`type=${f.issue_type.trim()}`, () => { f.issue_type = ""; filterInputs.issue_type.value = ""; });
    if (f.tag.trim()) addChip(`tag=${f.tag.trim()}`, () => { f.tag = ""; filterInputs.tag.value = ""; });
    if (f.unassigned) addChip("unassigned", () => { f.unassigned = false; filterInputs.unassigned.checked = false; filterInputs.assignee.disabled = false; });
    else if (f.assignee.trim()) addChip(`assignee=${f.assignee.trim()}`, () => { f.assignee = ""; filterInputs.assignee.value = ""; });
    if (f.pr_id.trim()) addChip(`pr=${f.pr_id.trim()}`, () => { f.pr_id = ""; filterInputs.pr_id.value = ""; });
    if (f.session_id.trim()) addChip(`session=${f.session_id.trim()}`, () => { f.session_id = ""; filterInputs.session_id.value = ""; });
    if (f.machine_name.trim()) addChip(`machine=${f.machine_name.trim()}`, () => { f.machine_name = ""; filterInputs.machine_name.value = ""; });
    if (f.meta.trim()) addChip(`meta=${f.meta.trim()}`, () => { f.meta = ""; filterInputs.meta.value = ""; });

    if (chips.length === 0) {
      activeFiltersEl.classList.add("hidden");
      return;
    }

    activeFiltersEl.classList.remove("hidden");
    for (const c of chips) {
      activeFiltersEl.append(
        el(
          "span",
          { class: "filter-chip" },
          c.label,
          el(
            "button",
            {
              type: "button",
              "aria-label": `Remove filter ${c.label}`,
              onClick: () => {
                c.clearFn();
                loadIssues();
              },
            },
            "×"
          )
        )
      );
    }

    activeFiltersEl.append(
      el(
        "button",
        {
          type: "button",
          class: "btn btn-ghost",
          onClick: () => {
            clearAllFilters();
            loadIssues();
          },
        },
        "Clear all"
      )
    );
  }

  function clearAllFilters() {
    Object.assign(state.filters, {
      q: "",
      state: "",
      priority: "",
      issue_type: "",
      tag: "",
      assignee: "",
      unassigned: false,
      pr_id: "",
      session_id: "",
      machine_name: "",
      meta: "",
    });
    for (const [k, input] of Object.entries(filterInputs)) {
      if (k === "unassigned") input.checked = false;
      else input.value = "";
    }
    filterInputs.assignee.disabled = false;
  }

  function applyQuickFilter(key, val) {
    state.filters[key] = val;
    if (filterInputs[key]) filterInputs[key].value = val;
    loadIssues();
  }

  async function loadIssues() {
    renderFilterChips();
    if (!state.projectId) {
      state.issues = [];
      render();
      return;
    }
    showBanner("");
    try {
      const qs = buildIssuesQuery();
      state.issues = await apiFetch(
        `/projects/${encodeURIComponent(state.projectId)}/issues?${qs}`
      );
      if (state.view === "graph") {
        state.graph = await apiFetch(`/projects/${encodeURIComponent(state.projectId)}/graph`);
      }
      render();
    } catch (err) {
      if (err.message !== "Unauthorized" && err.message !== "Missing API token") {
        showBanner(`Failed to load issues: ${err.message}`);
      }
    }
  }

  function setView(view) {
    state.view = ["board", "table", "graph"].includes(view) ? view : "board";
    localStorage.setItem(STORAGE_VIEW, state.view);
    btnViewBoard.setAttribute("aria-pressed", String(state.view === "board"));
    btnViewTable.setAttribute("aria-pressed", String(state.view === "table"));
    btnViewGraph.setAttribute("aria-pressed", String(state.view === "graph"));
    if (state.view === "graph" && state.projectId && !state.graph) {
      loadIssues();
    } else {
      render();
    }
  }

  function parseIssueNum(id) {
    const idx = id.lastIndexOf("-");
    if (idx === -1) return Number.MAX_SAFE_INTEGER;
    const n = Number(id.slice(idx + 1));
    return Number.isNaN(n) ? Number.MAX_SAFE_INTEGER : n;
  }

  function getSortedIssues(issues) {
    const dir = state.sortDir === "asc" ? 1 : -1;
    return [...issues].sort((a, b) => {
      let cmp = 0;
      switch (state.sortKey) {
        case "id":
          cmp = parseIssueNum(a.id) - parseIssueNum(b.id) || a.id.localeCompare(b.id);
          break;
        case "priority":
          cmp = a.priority - b.priority || parseIssueNum(a.id) - parseIssueNum(b.id);
          break;
        case "state":
          cmp = (STATE_ORDER[a.state] ?? 99) - (STATE_ORDER[b.state] ?? 99);
          break;
        case "type":
          cmp = String(a.issue_type).localeCompare(String(b.issue_type));
          break;
        case "title":
          cmp = a.title.localeCompare(b.title);
          break;
        case "assignee":
          cmp = (a.assignee || "").localeCompare(b.assignee || "");
          break;
        case "updated_at":
          cmp = new Date(a.updated_at).getTime() - new Date(b.updated_at).getTime();
          break;
      }
      return cmp * dir;
    });
  }

  function formatDate(iso) {
    if (!iso) return "-";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function renderPrElement(issue) {
    if (!issue.pr_id && !issue.pr_url) return null;
    const label = issue.pr_id || "PR";
    if (issue.pr_url) {
      return el(
        "a",
        {
          class: "pr-pill",
          href: issue.pr_url,
          target: "_blank",
          rel: "noopener noreferrer",
        },
        label
      );
    }
    return el("span", { class: "pr-pill" }, label);
  }

  function renderBoard() {
    boardView.innerHTML = "";
    const grouped = Object.fromEntries(STATES.map((s) => [s, []]));
    for (const issue of state.issues) {
      if (grouped[issue.state]) grouped[issue.state].push(issue);
    }

    for (const st of STATES) {
      const colIssues = grouped[st].sort(
        (a, b) => a.priority - b.priority || parseIssueNum(a.id) - parseIssueNum(b.id)
      );
      const cards = colIssues.map((issue) => {
        const metaEntries = Object.entries(issue.metadata || {});
        return el(
          "article",
          {
            class: "issue-card",
            "data-issue-id": issue.id,
            draggable: "true",
            onClick: () => openIssueDetail(issue.id),
            onDragstart: (e) => {
              e.dataTransfer.setData("text/plain", issue.id);
              e.currentTarget.classList.add("dragging");
            },
            onDragend: (e) => {
              e.currentTarget.classList.remove("dragging");
            },
          },
          el(
            "div",
            { class: "card-top" },
            el("span", { class: "issue-id" }, issue.id),
            el(
              "div",
              { class: "card-meta" },
              el("span", { class: `badge p-${issue.priority}` }, `P${issue.priority}`),
              el("span", { class: "badge" }, issue.issue_type)
            )
          ),
          el("h3", { class: "card-title" }, issue.title),
          el(
            "div",
            { class: "card-meta" },
            issue.assignee ? el("span", {}, `@${issue.assignee}`) : null,
            renderPrElement(issue),
            ...(issue.tags || []).map((t) =>
              el(
                "span",
                {
                  class: "tag-pill clickable-pill",
                  title: `Filter by tag ${t}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    applyQuickFilter("tag", t);
                  },
                },
                t
              )
            ),
            ...metaEntries.map(([k, v]) =>
              el(
                "span",
                {
                  class: "badge clickable-pill",
                  title: `Filter by ${k}=${v}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    applyQuickFilter("meta", `${k}=${v}`);
                  },
                },
                `${k}=${v}`
              )
            )
          )
        );
      });

      boardView.append(
        el(
          "div",
          {
            class: "kanban-col",
            "data-state": st,
            onDragover: (e) => {
              e.preventDefault();
              e.currentTarget.classList.add("drag-over");
            },
            onDragleave: (e) => {
              e.currentTarget.classList.remove("drag-over");
            },
            onDrop: async (e) => {
              e.preventDefault();
              e.currentTarget.classList.remove("drag-over");
              const issueId = e.dataTransfer.getData("text/plain");
              if (!issueId) return;
              const existing = state.issues.find((i) => i.id === issueId);
              if (existing && existing.state === st) return;
              try {
                await apiFetch(`/issues/${encodeURIComponent(issueId)}`, {
                  method: "PATCH",
                  body: { state: st },
                });
                await loadIssues();
              } catch (err) {
                showBanner(`Failed to move ${issueId}: ${err.message}`);
              }
            },
          },
          el(
            "div",
            { class: "kanban-col-header" },
            el("span", { class: `state-${st}` }, st),
            el("span", { class: "col-count" }, String(colIssues.length))
          ),
          el("div", { class: "kanban-cards" }, ...cards)
        )
      );
    }
  }

  function renderTable() {
    tableBody.innerHTML = "";
    const sorted = getSortedIssues(state.issues);

    document.querySelectorAll(".issues-table thead th[data-sort]").forEach((th) => {
      const key = th.getAttribute("data-sort");
      if (key === state.sortKey) {
        th.setAttribute("aria-sort", state.sortDir === "asc" ? "ascending" : "descending");
      } else {
        th.setAttribute("aria-sort", "none");
      }
    });

    for (const issue of sorted) {
      tableBody.append(
        el(
          "tr",
          {
            "data-issue-id": issue.id,
            onClick: () => openIssueDetail(issue.id),
          },
          el("td", {}, el("span", { class: "issue-id" }, issue.id)),
          el("td", {}, el("span", { class: `badge p-${issue.priority}` }, `P${issue.priority}`)),
          el("td", {}, el("span", { class: `badge state-${issue.state}` }, issue.state)),
          el("td", {}, el("span", { class: "badge" }, issue.issue_type)),
          el("td", {}, issue.title),
          el("td", {}, issue.assignee || "-"),
          el("td", {}, renderPrElement(issue) || "-"),
          el(
            "td",
            {},
            el(
              "div",
              { class: "card-meta" },
              ...(issue.tags || []).map((t) => el("span", { class: "tag-pill" }, t))
            )
          ),
          el("td", { class: "muted" }, formatDate(issue.updated_at))
        )
      );
    }
  }

  function svgEl(tag, attrs = {}, text = null) {
    const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v !== null && v !== undefined) node.setAttribute(k, String(v));
    }
    if (text !== null) node.textContent = text;
    return node;
  }

  function renderGraph() {
    graphCanvas.innerHTML = "";
    const graph = state.graph;
    if (!graph || !graph.issues || graph.issues.length === 0) {
      graphCanvas.append(el("p", { class: "muted" }, "No issues to visualize."));
      return;
    }

    const visibleIds = new Set(state.issues.map((i) => i.id));
    const issues = graph.issues.filter((i) => visibleIds.size === 0 || visibleIds.has(i.id));
    const idSet = new Set(issues.map((i) => i.id));
    const relations = (graph.relations || []).filter(
      (r) => idSet.has(r.from_issue_id) && idSet.has(r.to_issue_id)
    );

    // Directed dependency edges for topological layering:
    // parent: parent -> child; blocked_by: blocker -> blocked
    const incoming = Object.fromEntries(issues.map((i) => [i.id, []]));
    for (const r of relations) {
      if (r.relation_type === "parent" || r.relation_type === "blocked_by") {
        incoming[r.from_issue_id].push(r.to_issue_id);
      }
    }

    const depth = {};
    function getDepth(id, stack = new Set()) {
      if (depth[id] !== undefined) return depth[id];
      if (stack.has(id)) return 0;
      stack.add(id);
      const parents = incoming[id] || [];
      let d = 0;
      for (const p of parents) {
        d = Math.max(d, getDepth(p, stack) + 1);
      }
      stack.delete(id);
      depth[id] = d;
      return d;
    }

    const layers = new Map();
    for (const issue of issues) {
      const d = getDepth(issue.id);
      if (!layers.has(d)) layers.set(d, []);
      layers.get(d).push(issue);
    }

    const nodeW = 220;
    const nodeH = 66;
    const colGap = 80;
    const rowGap = 24;
    const pad = 28;

    const sortedCols = [...layers.keys()].sort((a, b) => a - b);
    const positions = {};
    let maxRows = 1;
    sortedCols.forEach((col, colIdx) => {
      const list = layers.get(col);
      maxRows = Math.max(maxRows, list.length);
      list.forEach((issue, rowIdx) => {
        positions[issue.id] = {
          x: pad + colIdx * (nodeW + colGap),
          y: pad + rowIdx * (nodeH + rowGap),
        };
      });
    });

    const width = Math.max(600, pad * 2 + sortedCols.length * nodeW + Math.max(0, sortedCols.length - 1) * colGap);
    const height = Math.max(320, pad * 2 + maxRows * nodeH + Math.max(0, maxRows - 1) * rowGap);

    const svg = svgEl("svg", { width, height, viewBox: `0 0 ${width} ${height}` });
    const defs = svgEl("defs");
    for (const [id, color] of [
      ["arrow-parent", "#6c8cff"],
      ["arrow-blocked", "#f6b73c"],
      ["arrow-relates", "#9aa3b8"],
    ]) {
      const marker = svgEl("marker", {
        id,
        viewBox: "0 0 10 10",
        refX: 9,
        refY: 5,
        markerWidth: 6,
        markerHeight: 6,
        orient: "auto-start-reverse",
      });
      marker.append(svgEl("path", { d: "M 0 1 L 10 5 L 0 9 z", fill: color }));
      defs.append(marker);
    }
    svg.append(defs);

    // Draw edges
    for (const r of relations) {
      const isDir = r.relation_type === "parent" || r.relation_type === "blocked_by";
      const src = positions[isDir ? r.to_issue_id : r.from_issue_id];
      const dst = positions[isDir ? r.from_issue_id : r.to_issue_id];
      if (!src || !dst) continue;

      const x1 = src.x + nodeW;
      const y1 = src.y + nodeH / 2;
      const x2 = dst.x;
      const y2 = dst.y + nodeH / 2;
      const cx = (x1 + x2) / 2;
      const d = `M ${x1} ${y1} C ${cx} ${y1}, ${cx} ${y2}, ${x2} ${y2}`;

      let stroke = "#9aa3b8";
      let dash = "3 4";
      let markerEnd = "url(#arrow-relates)";
      if (r.relation_type === "parent") {
        stroke = "#6c8cff";
        dash = "6 4";
        markerEnd = "url(#arrow-parent)";
      } else if (r.relation_type === "blocked_by") {
        stroke = "#f6b73c";
        dash = null;
        markerEnd = "url(#arrow-blocked)";
      }

      svg.append(
        svgEl("path", {
          d,
          fill: "none",
          stroke,
          "stroke-width": 1.8,
          "stroke-dasharray": dash,
          "marker-end": markerEnd,
        })
      );
    }

    // Draw nodes
    const stateColors = {
      open: "#6c8cff",
      processing: "#f6b73c",
      review: "#c084fc",
      done: "#3ddc97",
      closed: "#7a8499",
    };

    for (const issue of issues) {
      const pos = positions[issue.id];
      const g = svgEl("g", {
        class: "graph-node",
        transform: `translate(${pos.x}, ${pos.y})`,
      });
      g.addEventListener("click", () => openIssueDetail(issue.id));

      g.append(svgEl("rect", { width: nodeW, height: nodeH }));
      g.append(
        svgEl("rect", {
          x: 0,
          y: 0,
          width: 5,
          height: nodeH,
          fill: stateColors[issue.state] || "#6c8cff",
          rx: 2,
        })
      );
      g.append(svgEl("text", { x: 14, y: 22, class: "g-id" }, issue.id));
      g.append(
        svgEl(
          "text",
          { x: nodeW - 10, y: 22, class: "g-meta", "text-anchor": "end" },
          `P${issue.priority} · ${issue.state}`
        )
      );
      const shortTitle = issue.title.length > 28 ? `${issue.title.slice(0, 27)}…` : issue.title;
      g.append(svgEl("text", { x: 14, y: 45, class: "g-title" }, shortTitle));
      svg.append(g);
    }

    graphCanvas.append(svg);
  }

  function render() {
    const count = state.issues.length;
    issueCountEl.textContent = `${count} issue${count === 1 ? "" : "s"}`;

    if (!state.projectId) {
      boardView.classList.add("hidden");
      tableView.classList.add("hidden");
      graphView.classList.add("hidden");
      emptyStateEl.textContent = state.token
        ? "No projects found. Create one with `tl init <slug>`."
        : "Set your API token to load projects.";
      emptyStateEl.classList.remove("hidden");
      return;
    }

    emptyStateEl.classList.add("hidden");
    boardView.classList.toggle("hidden", state.view !== "board");
    tableView.classList.toggle("hidden", state.view !== "table");
    graphView.classList.toggle("hidden", state.view !== "graph");

    if (state.view === "board") {
      renderBoard();
    } else if (state.view === "table") {
      renderTable();
    } else {
      renderGraph();
    }
  }

  // Event listeners
  projectSelect.addEventListener("change", () => {
    state.projectId = projectSelect.value;
    localStorage.setItem(STORAGE_PROJECT, state.projectId);
    loadIssues();
    connectEventStream();
  });

  btnViewBoard.addEventListener("click", () => setView("board"));
  btnViewTable.addEventListener("click", () => setView("table"));
  btnViewGraph.addEventListener("click", () => setView("graph"));
  btnRefresh.addEventListener("click", () => loadIssues());
  btnAuth.addEventListener("click", () => openAuthModal());
  authClose.addEventListener("click", () => authDialog.close());

  authDialog.addEventListener("click", (e) => {
    if (e.target === authDialog) authDialog.close();
  });

  authClear.addEventListener("click", () => {
    state.token = "";
    localStorage.removeItem(STORAGE_TOKEN);
    authInput.value = "";
    authDialog.close();
    state.projects = [];
    state.projectId = "";
    state.issues = [];
    render();
  });

  authForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const token = authInput.value.trim();
    if (!token) return;
    state.token = token;
    localStorage.setItem(STORAGE_TOKEN, token);
    authError.classList.add("hidden");
    try {
      await loadProjects();
      authDialog.close();
    } catch {
      // openAuthModal already displayed the error
    }
  });

  document.querySelectorAll(".issues-table thead th[data-sort]").forEach((th) => {
    th.addEventListener("click", () => {
      const key = th.getAttribute("data-sort");
      if (state.sortKey === key) {
        state.sortDir = state.sortDir === "asc" ? "desc" : "asc";
      } else {
        state.sortKey = key;
        state.sortDir = "asc";
      }
      renderTable();
    });
  });

  // Filter listeners
  function scheduleFilterReload() {
    clearTimeout(filterDebounceTimer);
    filterDebounceTimer = setTimeout(() => loadIssues(), 220);
  }

  for (const key of ["q", "issue_type", "tag", "assignee", "pr_id", "session_id", "machine_name", "meta"]) {
    filterInputs[key].addEventListener("input", (e) => {
      state.filters[key] = e.target.value;
      scheduleFilterReload();
    });
  }

  for (const key of ["state", "priority"]) {
    filterInputs[key].addEventListener("change", (e) => {
      state.filters[key] = e.target.value;
      loadIssues();
    });
  }

  filterInputs.unassigned.addEventListener("change", (e) => {
    state.filters.unassigned = e.target.checked;
    filterInputs.assignee.disabled = e.target.checked;
    loadIssues();
  });

  async function openIssueDetail(issueId) {
    drawerBadges.innerHTML = "";
    drawerTitle.textContent = issueId;
    drawerContent.innerHTML = "";
    drawerContent.append(el("p", { class: "muted" }, "Loading issue details…"));
    if (!issueDrawer.open) {
      issueDrawer.showModal();
    }

    try {
      const detail = await apiFetch(`/issues/${encodeURIComponent(issueId)}`);
      renderIssueDetail(detail);
    } catch (err) {
      drawerContent.innerHTML = "";
      drawerContent.append(el("p", { class: "error-text" }, `Failed to load issue: ${err.message}`));
    }
  }

  function renderIssueDetail(detail) {
    const issue = detail.issue || detail;
    drawerBadges.innerHTML = "";
    drawerBadges.append(
      el("span", { class: "issue-id" }, issue.id),
      el("span", { class: `badge p-${issue.priority}` }, `P${issue.priority}`),
      el("span", { class: `badge state-${issue.state}` }, issue.state),
      el("span", { class: "badge" }, issue.issue_type)
    );
    drawerTitle.textContent = issue.title;
    drawerContent.innerHTML = "";

    // Quick Action Bar
    const stateSelect = el(
      "select",
      {
        class: "filter-input",
        "aria-label": "Change issue state",
        onChange: async (e) => {
          try {
            const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}`, {
              method: "PATCH",
              body: { state: e.target.value },
            });
            renderIssueDetail(updated);
            await loadIssues();
          } catch (err) {
            showBanner(`Failed to update state: ${err.message}`);
          }
        },
      },
      ...STATES.map((s) => el("option", { value: s, selected: s === issue.state ? "selected" : null }, s))
    );

    const prioSelect = el(
      "select",
      {
        class: "filter-input",
        "aria-label": "Change issue priority",
        onChange: async (e) => {
          try {
            const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}`, {
              method: "PATCH",
              body: { priority: Number(e.target.value) },
            });
            renderIssueDetail(updated);
            await loadIssues();
          } catch (err) {
            showBanner(`Failed to update priority: ${err.message}`);
          }
        },
      },
      ...[0, 1, 2, 3, 4, 5].map((p) =>
        el("option", { value: p, selected: p === issue.priority ? "selected" : null }, `P${p}`)
      )
    );

    const claimBtn = issue.assignee
      ? el(
          "button",
          {
            type: "button",
            class: "btn btn-ghost",
            onClick: async () => {
              try {
                const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}/unclaim`, {
                  method: "POST",
                  body: { reopen: true },
                });
                renderIssueDetail(updated);
                await loadIssues();
              } catch (err) {
                showBanner(`Failed to unclaim: ${err.message}`);
              }
            },
          },
          "Unclaim"
        )
      : el(
          "button",
          {
            type: "button",
            class: "btn btn-primary",
            onClick: async () => {
              const author = getAuthor();
              if (!author) return;
              try {
                const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}/claim`, {
                  method: "POST",
                  body: { assignee: author },
                });
                renderIssueDetail(updated);
                await loadIssues();
              } catch (err) {
                showBanner(`Failed to claim: ${err.message}`);
              }
            },
          },
          "Claim"
        );

    const editPanel = el("form", { class: "edit-panel hidden" });
    const editTitle = el("input", { type: "text", value: issue.title, required: "true" });
    const editType = el("input", { type: "text", list: "issue-type-options", value: issue.issue_type });
    const editAssignee = el("input", { type: "text", value: issue.assignee || "", placeholder: "unassigned" });
    const editPrId = el("input", { type: "text", value: issue.pr_id || "", placeholder: "#42" });
    const editPrUrl = el("input", { type: "url", value: issue.pr_url || "", placeholder: "https://..." });
    const editTags = el("input", { type: "text", value: (issue.tags || []).join(", "), placeholder: "tag1, tag2" });
    const editDesc = el("textarea", { rows: "3" }, issue.description || "");
    const editErr = el("p", { class: "error-text hidden" });

    editPanel.append(
      el("label", { class: "field" }, el("span", {}, "Title"), editTitle),
      el(
        "div",
        { class: "form-grid" },
        el("label", { class: "field" }, el("span", {}, "Type"), editType),
        el("label", { class: "field" }, el("span", {}, "Assignee"), editAssignee),
        el("label", { class: "field" }, el("span", {}, "PR ID"), editPrId),
        el("label", { class: "field" }, el("span", {}, "PR URL"), editPrUrl)
      ),
      el("label", { class: "field" }, el("span", {}, "Tags (comma-separated)"), editTags),
      el("label", { class: "field" }, el("span", {}, "Description"), editDesc),
      editErr,
      el(
        "div",
        { class: "modal-actions" },
        el("button", { type: "button", class: "btn btn-ghost", onClick: () => editPanel.classList.add("hidden") }, "Cancel"),
        el("button", { type: "submit", class: "btn btn-primary" }, "Save Changes")
      )
    );

    editPanel.addEventListener("submit", async (e) => {
      e.preventDefault();
      editErr.classList.add("hidden");
      try {
        const tags = editTags.value
          .split(",")
          .map((t) => t.trim())
          .filter(Boolean);
        const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}`, {
          method: "PATCH",
          body: {
            title: editTitle.value.trim(),
            description: editDesc.value.trim() ? editDesc.value : null,
            issue_type: editType.value.trim() || undefined,
            assignee: editAssignee.value.trim() ? editAssignee.value.trim() : null,
            pr_id: editPrId.value.trim() ? editPrId.value.trim() : null,
            pr_url: editPrUrl.value.trim() ? editPrUrl.value.trim() : null,
            tags,
          },
        });
        renderIssueDetail(updated);
        await loadIssues();
      } catch (err) {
        editErr.textContent = err.message;
        editErr.classList.remove("hidden");
      }
    });

    const editToggleBtn = el(
      "button",
      {
        type: "button",
        class: "btn btn-ghost",
        onClick: () => editPanel.classList.toggle("hidden"),
      },
      "Edit"
    );

    drawerContent.append(
      el("div", { class: "drawer-actions" }, stateSelect, prioSelect, claimBtn, editToggleBtn),
      editPanel
    );

    // Overview grid
    const prNode = renderPrElement(issue) || el("span", { class: "muted" }, "-");
    const tagsNode =
      issue.tags && issue.tags.length > 0
        ? el(
            "div",
            { class: "card-meta" },
            ...issue.tags.map((t) => el("span", { class: "tag-pill" }, t))
          )
        : el("span", { class: "muted" }, "-");

    drawerContent.append(
      el(
        "div",
        { class: "detail-grid" },
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Project"), el("span", {}, issue.project_id)),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Assignee"), el("span", {}, issue.assignee || "Unassigned")),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "PR"), prNode),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Tags"), tagsNode),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Created"), el("span", {}, formatDate(issue.created_at))),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Updated"), el("span", {}, formatDate(issue.updated_at))),
        issue.closed_at
          ? el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Closed"), el("span", {}, formatDate(issue.closed_at)))
          : null
      )
    );

    // Description
    if (issue.description && issue.description.trim()) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, "Description"),
          el("p", { class: "detail-desc" }, issue.description)
        )
      );
    }

    // Metadata
    const metaEntries = Object.entries(issue.metadata || {});
    const metaKeyInput = el("input", { type: "text", placeholder: "key", required: "true" });
    const metaValInput = el("input", { type: "text", placeholder: "value", required: "true" });
    const metaForm = el(
      "form",
      {
        class: "inline-form",
        onSubmit: async (e) => {
          e.preventDefault();
          const k = metaKeyInput.value.trim();
          const v = metaValInput.value.trim();
          if (!k) return;
          try {
            const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}/meta`, {
              method: "PUT",
              body: { entries: { [k]: v } },
            });
            renderIssueDetail(updated);
            await loadIssues();
          } catch (err) {
            showBanner(`Failed to set metadata: ${err.message}`);
          }
        },
      },
      metaKeyInput,
      metaValInput,
      el("button", { type: "submit", class: "btn btn-ghost" }, "Set")
    );

    drawerContent.append(
      el(
        "section",
        { class: "drawer-section" },
        el("h3", {}, `Metadata (${metaEntries.length})`),
        metaEntries.length > 0
          ? el(
              "table",
              { class: "meta-table" },
              el(
                "tbody",
                {},
                ...metaEntries.map(([k, v]) =>
                  el(
                    "tr",
                    {},
                    el("td", {}, k),
                    el("td", {}, v),
                    el(
                      "td",
                      { style: "width: 32px; text-align: right;" },
                      el(
                        "button",
                        {
                          type: "button",
                          class: "meta-del-btn",
                          title: `Remove ${k}`,
                          "aria-label": `Remove metadata ${k}`,
                          onClick: async () => {
                            try {
                              const updated = await apiFetch(
                                `/issues/${encodeURIComponent(issue.id)}/meta/${encodeURIComponent(k)}`,
                                { method: "DELETE" }
                              );
                              renderIssueDetail(updated);
                              await loadIssues();
                            } catch (err) {
                              showBanner(`Failed to delete metadata: ${err.message}`);
                            }
                          },
                        },
                        "×"
                      )
                    )
                  )
                )
              )
            )
          : el("p", { class: "muted" }, "No metadata yet."),
        metaForm
      )
    );

    // Relations
    const relations = detail.relations || [];
    if (relations.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Relations (${relations.length})`),
          el(
            "div",
            { class: "rel-list" },
            ...relations.map((r) => {
              const isOutgoing = r.from_issue_id === issue.id;
              const otherId = isOutgoing ? r.to_issue_id : r.from_issue_id;
              return el(
                "div",
                { class: "rel-item" },
                isOutgoing
                  ? [
                      el("span", { class: "muted" }, r.from_issue_id),
                      el("span", { class: "badge" }, r.relation_type),
                      el("button", { type: "button", class: "link-btn", onClick: () => openIssueDetail(otherId) }, otherId),
                    ]
                  : [
                      el("button", { type: "button", class: "link-btn", onClick: () => openIssueDetail(otherId) }, otherId),
                      el("span", { class: "badge" }, r.relation_type),
                      el("span", { class: "muted" }, r.to_issue_id),
                    ]
              );
            })
          )
        )
      );
    }

    // Commits
    const commits = detail.commits || [];
    if (commits.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Commits (${commits.length})`),
          el(
            "div",
            { class: "timeline-list" },
            ...commits.map((c) =>
              el(
                "div",
                { class: "timeline-item" },
                el(
                  "div",
                  { class: "timeline-meta" },
                  el("code", { title: c.sha }, c.sha.slice(0, 10)),
                  c.branch ? el("span", { class: "badge" }, c.branch) : null,
                  el("span", {}, formatDate(c.created_at))
                ),
                c.message ? el("div", {}, c.message) : null
              )
            )
          )
        )
      );
    }

    // Agent Sessions
    const sessions = detail.sessions || [];
    if (sessions.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Agent Sessions (${sessions.length})`),
          el(
            "div",
            { class: "timeline-list" },
            ...sessions.map((s) =>
              el(
                "div",
                { class: "timeline-item" },
                el(
                  "div",
                  { class: "timeline-meta" },
                  el("span", { class: "badge" }, s.machine_name),
                  el("code", {}, s.session_id),
                  el("span", {}, `by ${s.author}`),
                  el("span", {}, formatDate(s.created_at))
                ),
                s.summary
                  ? el(
                      "details",
                      { class: "session-summary", open: true },
                      el("summary", {}, "Session summary"),
                      el("pre", {}, s.summary)
                    )
                  : null
              )
            )
          )
        )
      );
    }

    // Logs
    const logs = detail.logs || [];
    const logInput = el("input", { type: "text", placeholder: "Add a progress log note…", required: "true" });
    const logForm = el(
      "form",
      {
        class: "inline-form",
        onSubmit: async (e) => {
          e.preventDefault();
          const msg = logInput.value.trim();
          if (!msg) return;
          const author = getAuthor() || "web-user";
          try {
            await apiFetch(`/issues/${encodeURIComponent(issue.id)}/logs`, {
              method: "POST",
              body: { author, message: msg },
            });
            await openIssueDetail(issue.id);
          } catch (err) {
            showBanner(`Failed to add log: ${err.message}`);
          }
        },
      },
      logInput,
      el("button", { type: "submit", class: "btn btn-ghost" }, "Add Log")
    );

    drawerContent.append(
      el(
        "section",
        { class: "drawer-section" },
        el("h3", {}, `Logs (${logs.length})`),
        logs.length > 0
          ? el(
              "div",
              { class: "timeline-list" },
              ...logs.map((l) =>
                el(
                  "div",
                  { class: "timeline-item" },
                  el(
                    "div",
                    { class: "timeline-meta" },
                    el("strong", {}, l.author),
                    el("span", {}, formatDate(l.created_at))
                  ),
                  el("div", {}, l.message)
                )
              )
            )
          : null,
        logForm
      )
    );
  }

  btnNewIssue.addEventListener("click", () => {
    if (!state.projectId) {
      showBanner("Select or create a project before creating an issue.");
      return;
    }
    createForm.reset();
    createError.classList.add("hidden");
    createDialog.showModal();
    document.getElementById("create-title").focus();
  });

  createClose.addEventListener("click", () => createDialog.close());
  createCancel.addEventListener("click", () => createDialog.close());
  createDialog.addEventListener("click", (e) => {
    if (e.target === createDialog) createDialog.close();
  });

  createForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    createError.classList.add("hidden");
    try {
      const metadata = parseKvString(document.getElementById("create-meta").value);
      const tags = document
        .getElementById("create-tags")
        .value.split(",")
        .map((t) => t.trim())
        .filter(Boolean);
      const payload = {
        title: document.getElementById("create-title").value.trim(),
        issue_type: document.getElementById("create-type").value.trim() || undefined,
        priority: Number(document.getElementById("create-priority").value),
        state: document.getElementById("create-state").value,
        assignee: document.getElementById("create-assignee").value.trim() || null,
        pr_id: document.getElementById("create-pr-id").value.trim() || null,
        pr_url: document.getElementById("create-pr-url").value.trim() || null,
        tags,
        metadata,
        description: document.getElementById("create-desc").value.trim() || null,
      };
      const created = await apiFetch(
        `/projects/${encodeURIComponent(state.projectId)}/issues`,
        { method: "POST", body: payload }
      );
      createDialog.close();
      await loadIssues();
      renderIssueDetail(created);
      if (!issueDrawer.open) issueDrawer.showModal();
    } catch (err) {
      createError.textContent = err.message;
      createError.classList.remove("hidden");
    }
  });

  drawerClose.addEventListener("click", () => issueDrawer.close());
  issueDrawer.addEventListener("click", (e) => {
    if (e.target === issueDrawer) issueDrawer.close();
  });

  // Live SSE auto-refresh stream (uses fetch so Bearer auth header is sent)
  let sseController = null;
  let sseReconnectTimer = null;
  let sseRefreshTimer = null;

  function disconnectEventStream() {
    clearTimeout(sseReconnectTimer);
    if (sseController) {
      sseController.abort();
      sseController = null;
    }
  }

  async function connectEventStream() {
    disconnectEventStream();
    if (!state.token || !state.projectId) return;

    const controller = new AbortController();
    sseController = controller;
    const url = `/api/v1/events?project=${encodeURIComponent(state.projectId)}`;

    try {
      const resp = await fetch(url, {
        headers: {
          Authorization: `Bearer ${state.token}`,
          Accept: "text/event-stream",
        },
        signal: controller.signal,
      });
      if (!resp.ok || !resp.body) return;

      const reader = resp.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";

      while (true) {
        const { value, done } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        let idx;
        while ((idx = buffer.indexOf("\n\n")) !== -1) {
          const chunk = buffer.slice(0, idx);
          buffer = buffer.slice(idx + 2);
          if (chunk.includes("data:")) {
            clearTimeout(sseRefreshTimer);
            sseRefreshTimer = setTimeout(() => loadIssues(), 150);
          }
        }
      }
    } catch (err) {
      if (err && err.name === "AbortError") return;
    }

    if (sseController === controller && state.token && state.projectId) {
      sseReconnectTimer = setTimeout(() => connectEventStream(), 3000);
    }
  }

  // Expose state/hooks for subsequent UI extensions
  window.TL_UI = { state, apiFetch, loadProjects, loadIssues, render, openIssueDetail, el };

  // Boot
  (async function init() {
    setView(state.view);
    await checkHealth();
    if (state.token) {
      try {
        await loadProjects();
      } catch {
        // handled in apiFetch
      }
    } else {
      render();
      openAuthModal();
    }
  })();
})();
