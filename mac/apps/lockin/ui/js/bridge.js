/*
 * lockin' bridge: recreates the Electron `window.lockin` API on Tauri.
 *
 * Rust (src-tauri) owns the document, saving, tracking, timers and the menu
 * bar. This file keeps a working copy for the UI, runs the original data
 * logic from electron/main.cjs (ported with only the I/O swapped), and sends
 * each changed top-level key back with `lk_commit`.
 *
 * The stored document never contains base64 images or file URLs: display
 * URLs are derived from the asset paths in publicState().
 */
(() => {
  "use strict";
  const TAURI = window.__TAURI__;
  if (!TAURI) {
    console.error("[lockin] Tauri globals missing");
    return;
  }
  const invoke = TAURI.core.invoke;
  const convertFileSrc = TAURI.core.convertFileSrc;
  const listen = TAURI.event.listen;

  // ───────────────────────── constants (from main.cjs) ─────────────────────────
  const APPEARANCE_MODE_KEYS = ["normal", "lockin"];
  // ── UI skin: "studio" (2026-12 redesign, default) or "classic" (the original look).
  // Switch from the devtools console with lockinUI('classic') / lockinUI('studio').
  const LK_UI = (() => { try { return localStorage.getItem("lockin-ui") === "classic" ? "classic" : "studio"; } catch { return "studio"; } })();
  if (LK_UI === "studio") { document.documentElement.classList.add("lk-studio"); window.__lkStudio = true; }
  window.lockinUI = (v) => { try { localStorage.setItem("lockin-ui", v === "classic" ? "classic" : "studio"); } catch {} location.reload(); };

  const APPEARANCE_SETTING_KEYS = [
    "theme", "accent", "wallpaperImageDataUrl", "wallpaperImageName", "wallpaperAssetPath", "wallpaperBlur",
    "widgetBlur", "widgetTransparency", "primaryColor", "secondaryColor", "motionBlur", "motionBlurEnabled", "motionBlurQuality"
  ];
  const goalPalette = ["#42d392", "#5bc0eb", "#f7b267", "#ff6b6b", "#b084f5", "#4ecdc4", "#ff9f1c", "#ef5da8", "#58a6ff", "#f2cc60", "#2dd4bf", "#a3e635"];
  const goalIcons = ["BookOpen", "Clapperboard", "Box", "Code2", "Pencil", "Sparkles", "Target"];
  const OFFLINE_PLAYLIST = "offline-playlist";
  const baseLockInTimerPresets = [
    { id: "pomodoro", minutes: 25 }, { id: "30-min", minutes: 30 }, { id: "45-min", minutes: 45 }, { id: "50-min", minutes: 50 }
  ];
  const IMAGE_EXTS = ["png", "jpg", "jpeg", "heic", "webp"];
  const VIDEO_EXTS = ["mp4", "mov", "m4v", "webm"];
  const AUDIO_EXTS = ["mp3", "m4a", "wav", "ogg", "flac"];

  // ───────────────────────── small helpers ─────────────────────────
  const uuid = () => (crypto.randomUUID ? crypto.randomUUID() : `${Date.now().toString(16)}-${Math.random().toString(16).slice(2)}`);
  const createId = (prefix) => `${prefix}_${uuid()}`;
  const randomGoalColor = () => goalPalette[Math.floor(Math.random() * goalPalette.length)];
  const pad = (v) => String(v).padStart(2, "0");
  const localDateKey = (d = new Date()) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  const has = (o, k) => Object.prototype.hasOwnProperty.call(o || {}, k);
  const basename = (p) => String(p || "").split(/[\\/]/).pop() || "";
  const extname = (p) => {
    const b = basename(p);
    const i = b.lastIndexOf(".");
    return i > 0 ? b.slice(i) : "";
  };
  const stripExt = (p) => basename(p).slice(0, basename(p).length - extname(p).length);
  const normalizeAssetPath = (p) => String(p || "").replace(/\\/g, "/");
  const normalizeHexColor = (value, fallback = "#42d392") => (/^#[0-9a-fA-F]{6}$/.test(String(value || "").trim()) ? String(value).trim() : fallback);
  const appearanceModeKey = (v) => (String(v || "").trim().toLowerCase() === "lockin" ? "lockin" : "normal");
  const activeAppearanceModeKey = (src) => appearanceModeKey(src && src.lockinMode ? "lockin" : "normal");
  const clone = (v) => (typeof structuredClone === "function" ? structuredClone(v) : JSON.parse(JSON.stringify(v)));
  const timestamp = () => new Date().toISOString().replace(/[:.]/g, "-");
  const cleanError = (e) => (e && e.message ? e.message : String(e));
  const parseStoredDate = (v) => {
    if (!v) return null;
    const d = new Date(v);
    return Number.isNaN(d.getTime()) ? null : d;
  };

  const goalAssetPath = (id) => `assets/goal-${id}.png`;
  const audioPlaylistAssetPath = (id) => `assets/playlists/${id}.png`;
  const safeExt = (fileName) => {
    const e = extname(fileName).toLowerCase() || ".mp3";
    return /^[.][a-z0-9]{1,8}$/.test(e) ? e : ".mp3";
  };
  const audioTrackAssetPath = (id, fileName) => `assets/audio/${id}${safeExt(fileName)}`;
  const timerBellAssetPath = (fileName) => `assets/timer-bell/bell${safeExt(fileName)}`;
  const alertSoundAssetPath = (fileName) => `assets/alert-sound/alert${safeExt(fileName)}`;

  // ───────────────────────── lock-in presets ─────────────────────────
  function lockInPresetDurationSeconds(preset) {
    if (!preset || typeof preset !== "object") return 0;
    const ds = Number(preset.durationSeconds);
    if (Number.isFinite(ds) && ds > 0) return Math.round(ds);
    const m = Number(preset.minutes);
    if (Number.isFinite(m) && m > 0) return Math.round(m * 60);
    return 0;
  }
  function formatLockInPresetLabel(durationSeconds) {
    const total = Math.max(1, Math.round(Number(durationSeconds) || 0));
    const h = Math.floor(total / 3600), m = Math.floor((total % 3600) / 60), s = total % 60;
    if (h && m) return `${h}h ${m}m`;
    if (h) return s ? `${h}h ${s}s` : `${h}h`;
    if (m) return s ? `${m}m ${s}s` : `${m} min`;
    return `${s}s`;
  }
  function makeDefaultModeSwitchTimer() {
    return { active: false, targetMode: "normal", revertMode: "normal", durationSeconds: 0, startedAt: null, endsAt: null };
  }
  function cloneLockInPreset(preset) {
    const ds = lockInPresetDurationSeconds(preset);
    return {
      id: String((preset && preset.id) || createId("lockin-preset")),
      label: String((preset && preset.label) || formatLockInPresetLabel(ds)).trim() || formatLockInPresetLabel(ds),
      durationSeconds: ds
    };
  }
  function normalizeLockInTimerPresets(candidate) {
    const source = Array.isArray(candidate) && candidate.length ? candidate : baseLockInTimerPresets;
    const seen = new Set();
    const out = [];
    for (const p of source) {
      const next = cloneLockInPreset(p);
      if (!next.id || seen.has(next.id) || next.durationSeconds <= 0) continue;
      seen.add(next.id);
      out.push(next);
    }
    return out.length ? out : baseLockInTimerPresets.map(cloneLockInPreset);
  }
  function defaultLockInPreset() {
    const presets = normalizeLockInTimerPresets(baseLockInTimerPresets);
    return presets.find((p) => p.id === "50-min") || presets[0];
  }

  // ───────────────────────── audio collections ─────────────────────────
  const isSystemAudioPlaylist = (id) => id === OFFLINE_PLAYLIST;
  function makeSystemAudioPlaylist(_kind, now = new Date().toISOString()) {
    return { id: OFFLINE_PLAYLIST, name: "Offline playlist", kind: "offline", system: true, imageDataUrl: "", imageAssetPath: "", createdAt: now, trackIds: [] };
  }
  function inferTrackSourceType(track) {
    if (track && track.sourceUrl && !track.assetPath) return "direct";
    return "offline";
  }
  function normalizeAudioTrack(track, index = 0, fallbackCreatedAt = new Date().toISOString()) {
    const id = String((track && track.id) || createId("track"));
    const sourceType = inferTrackSourceType(track);
    const rawFileName = String((track && track.fileName) || (track && track.name) || `track-${index + 1}.mp3`).trim() || `track-${index + 1}.mp3`;
    const safeName = String((track && track.name) || stripExt(rawFileName)).trim() || `Track ${index + 1}`;
    const sourceUrl = String((track && track.sourceUrl) || "").trim();
    return {
      id,
      name: safeName,
      fileName: rawFileName,
      sourceType,
      sourceUrl,
      videoId: String((track && track.videoId) || "").trim(),
      playlistSourceId: String((track && track.playlistSourceId) || "").trim(),
      thumbnailUrl: String((track && track.thumbnailUrl) || "").trim(),
      // Song cover (assets/thumbs/…) and the video that becomes the wallpaper
      // while this song plays (assets/videos/…).
      thumbAssetPath: normalizeAssetPath((track && track.thumbAssetPath) || ""),
      videoAssetPath: normalizeAssetPath((track && track.videoAssetPath) || ""),
      // the video file has the song's sound in it, so it is what plays (music-engine.js)
      // (`<id>-av.<ext>` files are always merged ones, made by lk_merge_av)
      videoHasAudio: Boolean(track && track.videoAssetPath && (track.videoHasAudio || /-av\.[a-z0-9]+$/i.test(String(track.videoAssetPath)))),
      ...(track && track.videoMergeError ? { videoMergeError: String(track.videoMergeError) } : {}),
      assetPath: sourceType === "offline" ? normalizeAssetPath((track && track.assetPath) || audioTrackAssetPath(id, rawFileName)) : "",
      durationSeconds: Math.max(0, Math.round(Number(track && track.durationSeconds) || 0)),
      fileUrl: sourceType === "direct" ? sourceUrl : "",
      createdAt: String((track && track.createdAt) || fallbackCreatedAt)
    };
  }
  function normalizeAudioPlaylist(playlist, index = 0, validTrackIds = new Set(), fallbackCreatedAt = new Date().toISOString()) {
    const kind = String((playlist && playlist.kind) || "custom").trim().toLowerCase();
    const system = Boolean(playlist && playlist.system) || isSystemAudioPlaylist(playlist && playlist.id);
    const id = String((playlist && playlist.id) || "").trim() || (system ? OFFLINE_PLAYLIST : createId("playlist"));
    const trackIds = Array.isArray(playlist && playlist.trackIds)
      ? Array.from(new Set(playlist.trackIds.map((t) => String(t || "").trim()).filter((t) => validTrackIds.has(t))))
      : [];
    return {
      id,
      name: system && kind === "offline" ? "Offline playlist" : String((playlist && playlist.name) || `Playlist ${index + 1}`).trim() || `Playlist ${index + 1}`,
      kind: system ? "offline" : "custom",
      system,
      imageDataUrl: "",
      imageAssetPath: system ? "" : normalizeAssetPath((playlist && playlist.imageAssetPath) || ""),
      createdAt: String((playlist && playlist.createdAt) || fallbackCreatedAt),
      trackIds
    };
  }
  function orderTrackIdsByPrevious(trackIds = [], previous = []) {
    const valid = new Set(trackIds);
    const ordered = [];
    for (const id of previous || []) if (valid.has(id) && !ordered.includes(id)) ordered.push(id);
    for (const id of trackIds) if (!ordered.includes(id)) ordered.push(id);
    return ordered;
  }
  function syncAudioCollections(audio, fallbackCreatedAt = new Date().toISOString()) {
    const tracks = Array.isArray(audio && audio.tracks) ? audio.tracks.map((t, i) => normalizeAudioTrack(t, i, fallbackCreatedAt)) : [];
    const trackMap = new Map(tracks.map((t) => [t.id, t]));
    const validTrackIds = new Set(trackMap.keys());
    const candidates = Array.isArray(audio && audio.playlists) ? audio.playlists : [];
    const playlists = [];
    const seen = new Set();
    for (const p of candidates) {
      const next = normalizeAudioPlaylist(p, playlists.length, validTrackIds, fallbackCreatedAt);
      if (!next.id || seen.has(next.id)) continue;
      seen.add(next.id);
      playlists.push(next);
    }
    const existingOffline = playlists.find((p) => p.id === OFFLINE_PLAYLIST);
    const custom = playlists.filter((p) => !isSystemAudioPlaylist(p.id));
    const offlineTrackIds = orderTrackIdsByPrevious(
      tracks.filter((t) => t.sourceType === "offline").map((t) => t.id),
      (existingOffline && existingOffline.trackIds) || []
    );
    audio.tracks = tracks;
    audio.playlists = [
      { ...(existingOffline || makeSystemAudioPlaylist("offline", fallbackCreatedAt)), id: OFFLINE_PLAYLIST, name: "Offline playlist", kind: "offline", system: true, imageDataUrl: "", imageAssetPath: "", trackIds: offlineTrackIds },
      ...custom.map((p) => ({ ...p, kind: "custom", system: false, trackIds: p.trackIds.filter((t) => validTrackIds.has(t)) }))
    ];
    const allowed = new Set(audio.playlists.map((p) => p.id));
    audio.activePlaylistId = allowed.has(audio.activePlaylistId) ? audio.activePlaylistId : (audio.playlists[0] && audio.playlists[0].id) || OFFLINE_PLAYLIST;
    audio.loopMode = ["off", "playlist", "shuffle", "track"].includes(audio.loopMode) ? audio.loopMode : "off";
    audio.volume = Math.max(0, Math.min(1, Number(audio.volume ?? 0.82)));
    audio.currentTimeSeconds = Math.max(0, Number(audio.currentTimeSeconds) || 0);
    audio.isPlaying = Boolean(audio.isPlaying);
    const active = audio.playlists.find((p) => p.id === audio.activePlaylistId) || audio.playlists[0];
    const activeIds = new Set((active && active.trackIds) || []);
    if (!trackMap.has(audio.activeTrackId) || !activeIds.has(audio.activeTrackId)) {
      audio.activeTrackId = (active && active.trackIds && active.trackIds[0]) || "";
      if (!audio.activeTrackId) {
        audio.currentTimeSeconds = 0;
        audio.isPlaying = false;
      }
    }
    return audio;
  }
  function makeDefaultAudioState(now = new Date().toISOString()) {
    return syncAudioCollections({ tracks: [], playlists: [makeSystemAudioPlaylist("offline", now)], activeTrackId: "", activePlaylistId: OFFLINE_PLAYLIST, volume: 0.82, loopMode: "off", currentTimeSeconds: 0, isPlaying: false }, now);
  }

  // ───────────────────────── appearance ─────────────────────────
  function makeDefaultAppearanceSettings(overrides = {}) {
    return {
      theme: "system", accent: "#42d392", wallpaperImageDataUrl: "", wallpaperImageName: "", wallpaperAssetPath: "",
      wallpaperBlur: 14, widgetBlur: 22, widgetTransparency: 0.12, primaryColor: "#42d392", secondaryColor: "#5bc0eb",
      motionBlur: 50, motionBlurEnabled: false, ...overrides
    };
  }
  function makeDefaultAppearanceModes() {
    const normal = makeDefaultAppearanceSettings();
    return { normal, lockin: { ...normal } };
  }
  function normalizeAppearanceSettings(candidate, fallback = makeDefaultAppearanceSettings()) {
    const n = { ...fallback, ...(candidate && typeof candidate === "object" ? candidate : {}) };
    n.theme = String(n.theme || fallback.theme || "system").trim() || "system";
    n.primaryColor = normalizeHexColor(n.primaryColor || n.accent, fallback.primaryColor || "#42d392");
    n.secondaryColor = normalizeHexColor(n.secondaryColor, fallback.secondaryColor || "#5bc0eb");
    n.accent = normalizeHexColor(n.accent || n.primaryColor, n.primaryColor);
    n.wallpaperImageDataUrl = "";
    n.wallpaperImageName = String(n.wallpaperImageName || "");
    n.wallpaperAssetPath = normalizeAssetPath(n.wallpaperAssetPath || "");
    n.wallpaperBlur = Math.max(0, Math.min(40, Number(n.wallpaperBlur) || 0));
    n.widgetBlur = Math.max(0, Math.min(40, Number(n.widgetBlur) || 0));
    n.widgetTransparency = Math.max(0, Math.min(0.72, Number(n.widgetTransparency) || 0));
    n.motionBlur = Math.max(0, Math.min(100, Number(n.motionBlur) || 0));
    n.motionBlurEnabled = Boolean(n.motionBlurEnabled);
    delete n.appearanceModes; // older saves nested a copy of every mode in here
    return n;
  }
  function buildAppearanceModes(sourceSettings = {}) {
    const fb = makeDefaultAppearanceModes();
    const src = sourceSettings && typeof sourceSettings === "object" ? sourceSettings : {};
    const cm = src.appearanceModes && typeof src.appearanceModes === "object" ? src.appearanceModes : {};
    const legacy = normalizeAppearanceSettings(src, fb.normal);
    return {
      normal: normalizeAppearanceSettings({ ...legacy, ...(cm.normal || {}) }, fb.normal),
      lockin: normalizeAppearanceSettings({ ...legacy, ...(cm.lockin || {}) }, fb.lockin)
    };
  }
  function updateAppearanceModeSettings(settings, modeKey, updates = {}) {
    const modes = settings.appearanceModes && typeof settings.appearanceModes === "object"
      ? {
          normal: normalizeAppearanceSettings(settings.appearanceModes.normal, makeDefaultAppearanceSettings()),
          lockin: normalizeAppearanceSettings(settings.appearanceModes.lockin, makeDefaultAppearanceSettings())
        }
      : makeDefaultAppearanceModes();
    const k = appearanceModeKey(modeKey);
    modes[k] = normalizeAppearanceSettings({ ...modes[k], ...(updates && typeof updates === "object" ? updates : {}) }, modes[k]);
    settings.appearanceModes = modes;
    return modes[k];
  }
  function syncActiveAppearanceSettings(target) {
    if (!target || !target.settings) return target;
    target.settings.appearanceModes = buildAppearanceModes(target.settings);
    const active = target.settings.appearanceModes[activeAppearanceModeKey(target)] || makeDefaultAppearanceSettings();
    for (const key of APPEARANCE_SETTING_KEYS) target.settings[key] = active[key];
    target.settings.accent = active.primaryColor;
    return target;
  }

  // ───────────────────────── defaults + normalisation ─────────────────────────
  function makeDefaultLockIn() {
    const preset = defaultLockInPreset();
    const ds = lockInPresetDurationSeconds(preset);
    return {
      selectedPresetId: preset.id,
      presets: normalizeLockInTimerPresets(baseLockInTimerPresets),
      timer: { durationSeconds: ds, remainingSeconds: ds, isRunning: false, startedAt: null, endsAt: null, completedAt: null },
      audio: makeDefaultAudioState(new Date().toISOString()),
      bell: { fileName: "", assetPath: "", fileUrl: "", volume: 0.82 }
    };
  }
  function makeDefaultData() {
    const now = new Date().toISOString();
    const g = (id, name, icon, color) => ({ id, name, icon, color, imageDataUrl: "", imageAssetPath: "", createdAt: now });
    return {
      version: 5, createdAt: now, updatedAt: now, activeGoalId: "coding",
      goals: [g("studying", "Studying", "BookOpen", "#42d392"), g("editing", "Editing", "Clapperboard", "#5bc0eb"), g("blender", "Blender", "Box", "#f7b267"), g("coding", "Coding", "Code2", "#ff6b6b")],
      tasks: [],
      usageSegments: [], usageMonthly: [], appRules: {}, customLocks: [], lockinMode: false,
      modeSwitchTimer: makeDefaultModeSwitchTimer(), lockIn: makeDefaultLockIn(),
      settings: {
        ...makeDefaultAppearanceSettings(), fontScale: 1, appearanceModes: makeDefaultAppearanceModes(),
        alertEnabled: false, alertMessage: "Stay locked in. This app is marked unproductive.", alertStopButtonLabel: "Stop sound",
        alertSound: { fileName: "", assetPath: "", fileUrl: "", volume: 0.82 },
        autoSaveIntervalSeconds: 15, lastSavedAt: null, trackingIntervalSeconds: 20, topAppsLimit: 25,
        autoStartTracking: true, launchAtLogin: false, minimizeToTrayOnClose: false, lastSyncAt: null,
        weekStartsOn: 1, lowMemoryMode: false, enableCaching: true
      }
    };
  }
  function parseMonthKey(v) {
    const m = /^(\d{4})-(\d{2})$/.exec(String(v || "").trim());
    return m && Number(m[2]) >= 1 && Number(m[2]) <= 12;
  }
  function normalizeData(candidate) {
    candidate = candidate && typeof candidate === "object" ? candidate : {};
    const fallback = makeDefaultData();
    const fbLockIn = makeDefaultLockIn();
    const goals = Array.isArray(candidate.goals) && candidate.goals.length ? candidate.goals : fallback.goals;
    const cLockIn = candidate.lockIn && typeof candidate.lockIn === "object" ? candidate.lockIn : {};
    const cMode = candidate.modeSwitchTimer && typeof candidate.modeSwitchTimer === "object" ? candidate.modeSwitchTimer : {};
    const presets = normalizeLockInTimerPresets(cLockIn.presets);
    const cTimer = cLockIn.timer && typeof cLockIn.timer === "object" ? cLockIn.timer : {};
    const cAudio = cLockIn.audio && typeof cLockIn.audio === "object" ? cLockIn.audio : {};
    const cBell = cLockIn.bell && typeof cLockIn.bell === "object" ? cLockIn.bell : {};
    const createdAt = String(candidate.createdAt || fallback.createdAt);
    const audio = syncAudioCollections(
      { ...makeDefaultAudioState(createdAt), ...cAudio, tracks: Array.isArray(cAudio.tracks) ? cAudio.tracks : [], playlists: Array.isArray(cAudio.playlists) ? cAudio.playlists : [] },
      createdAt
    );
    const n = {
      ...fallback,
      ...candidate,
      goals: goals.map((goal, i) => ({
        ...goal,
        icon: goal.icon || goalIcons[i % goalIcons.length],
        color: goal.color || goalPalette[i % goalPalette.length],
        imageDataUrl: "",
        imageAssetPath: normalizeAssetPath(goal.imageAssetPath || ""),
        createdAt: goal.createdAt || fallback.createdAt
      })),
      tasks: Array.isArray(candidate.tasks) ? candidate.tasks : [],
      usageSegments: Array.isArray(candidate.usageSegments) ? candidate.usageSegments : [],
      usageMonthly: Array.isArray(candidate.usageMonthly)
        ? candidate.usageMonthly
            .map((e) => ({
              monthKey: String((e && e.monthKey) || "").trim(),
              goalId: String((e && e.goalId) || ""),
              appName: String((e && e.appName) || "").trim(),
              durationSeconds: Math.max(0, Math.round(Number(e && e.durationSeconds) || 0))
            }))
            .filter((e) => e.monthKey && e.appName && e.durationSeconds > 0 && parseMonthKey(e.monthKey))
        : [],
      appRules: candidate.appRules && typeof candidate.appRules === "object" ? candidate.appRules : {},
      customLocks: Array.isArray(candidate.customLocks) ? candidate.customLocks : [],
      modeSwitchTimer: {
        ...makeDefaultModeSwitchTimer(),
        ...cMode,
        active: Boolean(cMode.active),
        targetMode: appearanceModeKey(cMode.targetMode),
        revertMode: appearanceModeKey(cMode.revertMode),
        durationSeconds: Math.max(0, Math.round(Number(cMode.durationSeconds) || 0)),
        startedAt: cMode.startedAt || null,
        endsAt: cMode.endsAt || null
      },
      lockinMode: Boolean(candidate.lockinMode),
      lockIn: {
        ...fbLockIn,
        ...cLockIn,
        presets,
        selectedPresetId: (presets.find((p) => p.id === cLockIn.selectedPresetId) || {}).id || fbLockIn.selectedPresetId,
        timer: {
          ...fbLockIn.timer,
          ...cTimer,
          durationSeconds: Math.max(1, Math.round(Number(cTimer.durationSeconds) || fbLockIn.timer.durationSeconds)),
          remainingSeconds: Math.max(0, Math.round(Number(cTimer.remainingSeconds) || Number(cTimer.durationSeconds) || fbLockIn.timer.remainingSeconds)),
          isRunning: Boolean(cTimer.isRunning),
          startedAt: cTimer.startedAt || null,
          endsAt: cTimer.endsAt || null,
          completedAt: cTimer.completedAt || null
        },
        audio,
        bell: {
          ...fbLockIn.bell,
          ...cBell,
          fileName: String(cBell.fileName || "").trim(),
          assetPath: normalizeAssetPath(cBell.assetPath || ""),
          fileUrl: "",
          volume: Number.isFinite(Number(cBell.volume)) ? Math.max(0, Math.min(1, Number(cBell.volume))) : fbLockIn.bell.volume
        }
      },
      settings: { ...fallback.settings, ...(candidate.settings || {}), appearanceModes: buildAppearanceModes(candidate.settings || {}) }
    };
    syncAudioCollections(n.lockIn.audio, createdAt);
    if (!n.modeSwitchTimer.active) n.modeSwitchTimer = makeDefaultModeSwitchTimer();
    const s = n.settings;
    s.alertEnabled = Boolean(s.alertEnabled);
    s.minimizeToTrayOnClose = Boolean(s.minimizeToTrayOnClose);
    s.launchAtLogin = Boolean(s.launchAtLogin);
    s.lowMemoryMode = Boolean(s.lowMemoryMode);
    s.enableCaching = Boolean(s.enableCaching);
    s.topAppsLimit = [10, 25, 50, 100, 250].includes(Number(s.topAppsLimit)) ? Number(s.topAppsLimit) : fallback.settings.topAppsLimit;
    s.alertMessage = String(s.alertMessage || "").trim() || fallback.settings.alertMessage;
    s.alertStopButtonLabel = String(s.alertStopButtonLabel || "").trim() || fallback.settings.alertStopButtonLabel;
    const cas = s.alertSound && typeof s.alertSound === "object" ? s.alertSound : {};
    s.alertSound = {
      ...fallback.settings.alertSound,
      ...cas,
      fileName: String(cas.fileName || "").trim(),
      assetPath: normalizeAssetPath(cas.assetPath || ""),
      fileUrl: "",
      volume: Number.isFinite(Number(cas.volume)) ? Math.max(0, Math.min(1, Number(cas.volume))) : 0.82
    };
    if (!n.goals.some((g) => g.id === n.activeGoalId)) n.activeGoalId = n.goals[0].id;
    return syncActiveAppearanceSettings(n);
  }

  // ───────────────────────── live state ─────────────────────────
  let data = null;
  let storageDirectory = "";
  let trackingStatus = { running: false, lastSampleAt: null, lastError: null, permissionHint: null };
  const assetVersion = Object.create(null);
  const bootVersion = Date.now().toString(36);
  const subs = { state: new Set(), alert: new Set(), navigate: new Set(), visibility: new Set() };
  const queued = { alert: [], navigate: [] };

  const bump = (rel) => {
    if (rel) assetVersion[normalizeAssetPath(rel)] = Date.now().toString(36);
  };
  // EVERY file (songs, videos, wallpapers, images, bell and alert sounds) loads from
  // Lockin's local server (Rust services/media_server.rs), never asset://: when WebKit
  // cancels an asset:// request (seek, wallpaper swap, page change) wry aborts the whole
  // app (panic.log: WKURLSchemeTask didFinish, 11 crashes 2026-12-09/10). The server sends
  // CORS, so pictures/videos read into a canvas set crossOrigin="anonymous".
  // asset:// is only a fallback while the server is not up.
  let mediaBase = "";
  function mediaUrl(rel) {
    if (!rel || !storageDirectory) return "";
    if (!mediaBase) return assetUrl(rel);
    const abs = `${storageDirectory.replace(/\/+$/, "")}/${rel}`;
    return `${mediaBase}/${encodeURIComponent(abs)}?v=${assetVersion[rel] || bootVersion}`;
  }
  function assetUrl(rel) {
    rel = normalizeAssetPath(rel);
    if (!rel || !storageDirectory) return "";
    if (mediaBase) return mediaUrl(rel);
    return `${convertFileSrc(`${storageDirectory.replace(/\/+$/, "")}/${rel}`)}?v=${assetVersion[rel] || bootVersion}`;
  }

  function refreshLockInTimerState(now = new Date()) {
    const timer = data && data.lockIn && data.lockIn.timer;
    if (!timer) return;
    timer.durationSeconds = Math.max(1, Math.ceil(Number(timer.durationSeconds) || 3000));
    if (!timer.isRunning) {
      timer.remainingSeconds = Math.max(0, Math.ceil(Number(timer.remainingSeconds) || timer.durationSeconds));
      return;
    }
    const endsAt = parseStoredDate(timer.endsAt);
    if (!endsAt) {
      Object.assign(timer, { isRunning: false, startedAt: null, endsAt: null });
      timer.remainingSeconds = Math.max(0, Math.ceil(Number(timer.remainingSeconds) || timer.durationSeconds));
      return;
    }
    const remaining = Math.max(0, Math.ceil((endsAt.getTime() - now.getTime()) / 1000));
    timer.remainingSeconds = remaining;
    if (remaining <= 0) Object.assign(timer, { isRunning: false, startedAt: null, endsAt: null, completedAt: now.toISOString() });
  }

  function publicState() {
    refreshLockInTimerState();
    const modes = {};
    for (const k of APPEARANCE_MODE_KEYS) {
      const a = (data.settings.appearanceModes && data.settings.appearanceModes[k]) || makeDefaultAppearanceSettings();
      modes[k] = { ...a, wallpaperImageDataUrl: a.wallpaperAssetPath ? assetUrl(a.wallpaperAssetPath) : "" };
    }
    const view = { ...data, settings: { ...data.settings, appearanceModes: modes } };
    const settings = { ...view.settings };
    const active = modes[activeAppearanceModeKey(data)] || makeDefaultAppearanceSettings();
    for (const key of APPEARANCE_SETTING_KEYS) settings[key] = active[key];
    settings.accent = active.primaryColor;
    // Every list and object goes out as a fresh copy: the UI is React and only
    // redraws when it receives new references (tasks edited in place never showed).
    const fresh = {};
    for (const [k, v] of Object.entries(data)) {
      if (Array.isArray(v)) fresh[k] = v.map((x) => (x && typeof x === "object" && !Array.isArray(x) ? { ...x } : x));
      else if (v && typeof v === "object") fresh[k] = Object.fromEntries(Object.entries(v).map(([kk, vv]) => [kk, vv && typeof vv === "object" ? (Array.isArray(vv) ? vv.slice() : { ...vv }) : vv]));
      else fresh[k] = v;
    }
    return {
      ...fresh,
      goals: data.goals.map((g) => ({ ...g, imageDataUrl: g.imageAssetPath ? assetUrl(g.imageAssetPath) : "" })),
      lockIn: {
        ...data.lockIn,
        audio: {
          ...data.lockIn.audio,
          tracks: data.lockIn.audio.tracks.map((t) => ({
            ...t,
            fileUrl: playUrl(t),
            thumbUrl: t.thumbAssetPath ? assetUrl(t.thumbAssetPath) : "",
            videoUrl: t.videoAssetPath ? mediaUrl(t.videoAssetPath) : ""
          })),
          playlists: data.lockIn.audio.playlists.map((p) => ({ ...p, imageDataUrl: p.imageAssetPath ? assetUrl(p.imageAssetPath) : "", imageAssetPath: p.imageAssetPath || "" }))
        },
        bell: { ...data.lockIn.bell, fileUrl: data.lockIn.bell && data.lockIn.bell.assetPath ? assetUrl(data.lockIn.bell.assetPath) : "" }
      },
      settings: {
        ...settings,
        storageDirectory,
        google: { clientId: "", hasClientSecret: false, connectedEmail: "", isConnected: false },
        trackingStatus,
        alertSound: { ...data.settings.alertSound, fileUrl: data.settings.alertSound && data.settings.alertSound.assetPath ? assetUrl(data.settings.alertSound.assetPath) : "" }
      }
    };
  }

  let emitScheduled = false;
  function broadcastState() {
    if (emitScheduled || !data) return;
    emitScheduled = true;
    queueMicrotask(() => {
      emitScheduled = false;
      if (!subs.state.size) return;
      const st = publicState();
      for (const cb of subs.state) {
        try { cb(st); } catch (e) { console.error(e); }
      }
    });
  }
  function dispatch(kind, payload) {
    if (kind === "alert" && data && data.lockinMode) showBlockScreen(payload);
    if (!subs[kind].size) {
      queued[kind].push(payload);
      return;
    }
    for (const cb of subs[kind]) {
      try { cb(payload); } catch (e) { console.error(e); }
    }
  }

  /** Send the given top-level keys to Rust (it saves them shortly after). */
  function commit(...keys) {
    const patch = {};
    for (const k of keys) patch[k] = data[k];
    return invoke("lk_commit", { patch });
  }
  /** Like commit, for background bookkeeping (playback position): saved at
   *  the autosave pace, no tray/timer refresh. */
  function commitQuiet(...keys) {
    const patch = {};
    for (const k of keys) patch[k] = data[k];
    return invoke("lk_commit", { patch, quiet: true });
  }

  async function loadFromRust() {
    try { mediaBase = (await invoke("lk_media_base")) || ""; } catch (e) { mediaBase = ""; }
    const r = await invoke("lk_boot");
    storageDirectory = r.storageDirectory || "";
    trackingStatus = r.trackingStatus || trackingStatus;
    data = normalizeData(r.data);
    data.lockinMode = Boolean(r.data && r.data.lockinMode);
    data.modeSwitchTimer = (r.data && r.data.modeSwitchTimer) || makeDefaultModeSwitchTimer();
    // Opening or un-hiding Lockin (the UI is rebuilt each time) never resumes the
    // last song on its own: it waits, paused at the same spot (Nimish, 2026-12-11).
    if (data.lockIn && data.lockIn.audio) data.lockIn.audio.isPlaying = false;
    // Store the normalised document (Rust keeps its own usage history + mode).
    await invoke("lk_replace", { data, keepUsage: true });
    return r;
  }

  const ready = (async () => {
    const r = await loadFromRust();
    await listen("lk-patch", (e) => {
      Object.assign(data, e.payload || {});
      if (e.payload && e.payload.lockIn) syncAudioCollections(data.lockIn.audio, data.createdAt);
      broadcastState();
    });
    await listen("lk-usage", (e) => {
      const op = e.payload || {};
      const segs = data.usageSegments;
      if (op.op === "push" && op.segment) segs.push(op.segment);
      else if (op.op === "last" && op.segment) {
        if (segs.length && segs[segs.length - 1].id === op.segment.id) segs[segs.length - 1] = op.segment;
        else segs.push(op.segment);
      } else if (op.op === "full") {
        data.usageSegments = op.usageSegments || [];
        data.usageMonthly = op.usageMonthly || [];
      }
      broadcastState();
    });
    await listen("lk-status", (e) => {
      trackingStatus = e.payload || trackingStatus;
      broadcastState();
    });
    await listen("lk-alert", (e) => dispatch("alert", e.payload));
    await listen("lk-navigate", (e) => dispatch("navigate", e.payload));
    // Hidden in the menu bar: the webview stays alive, so pause the wallpaper and
    // let the music visualiser idle; resume when the window comes back.
    await listen("lk-window", (e) => {
      const visible = !!(e.payload && e.payload.visible);
      window.__lkHidden = !visible;
      document.documentElement.classList.toggle("lk-window-hidden", !visible);
      // (the music engine is a .lk-song-video too, but music keeps playing while hidden)
      for (const v of document.querySelectorAll(".app-wallpaper-video, .lk-song-video:not(.lk-engine)")) { try { visible && !v.dataset.lkCovered && !v.dataset.lkHeld ? v.play().catch(() => {}) : v.pause(); } catch (_) {} }
      dispatch("visibility", { visible });
    });
    await listen("lk-app-rule", (e) => {
      const p = e.payload || {};
      setAppProductivityRule(p.goalId, p.appName, p.status === "neutral" ? null : p.status).then(broadcastState, console.error);
    });
    if (r.pendingAlert) dispatch("alert", r.pendingAlert);
    if (r.pendingNavigate) dispatch("navigate", { view: r.pendingNavigate });
  })();

  // ───────────────────────── native dialogs ─────────────────────────
  const dialogOpen = (options) => invoke("plugin:dialog|open", { options });
  const dialogSave = (options) => invoke("plugin:dialog|save", { options });
  const firstPath = (r) => (Array.isArray(r) ? r[0] : r) || "";

  // ───────────────────────── record helpers ─────────────────────────
  function ensureGoalExists(id) {
    const g = data.goals.find((x) => x.id === id);
    if (!g) throw new Error("That goal no longer exists.");
    return g;
  }
  function ensureTaskExists(id) {
    const t = data.tasks.find((x) => x.id === id);
    if (!t) throw new Error("That task no longer exists.");
    return t;
  }
  function ensureAudioTrackExists(id) {
    const t = data.lockIn.audio.tracks.find((x) => x.id === id);
    if (!t) throw new Error("That audio track no longer exists.");
    return t;
  }
  function ensureAudioPlaylistExists(id) {
    const p = data.lockIn.audio.playlists.find((x) => x.id === id);
    if (!p) throw new Error("That playlist no longer exists.");
    return p;
  }
  const getCustomPlaylistIdsForTrack = (trackId) =>
    (data.lockIn.audio.playlists || []).filter((p) => !p.system && Array.isArray(p.trackIds) && p.trackIds.includes(trackId)).map((p) => p.id);
  const syncAudioStateAndCollections = () => syncAudioCollections(data.lockIn.audio, data.createdAt || new Date().toISOString());
  const removeAsset = (rel) => (rel ? invoke("lk_remove_asset", { rel }).catch(() => {}) : Promise.resolve());
  const sanitizePlaylistName = (name, fallback = "New playlist") => String(name || "").trim().slice(0, 64) || fallback;

  async function removeAudioTrackCompletely(trackId) {
    const track = ensureAudioTrackExists(trackId);
    if (track.assetPath) await removeAsset(track.assetPath);
    if (track.thumbAssetPath) await removeAsset(track.thumbAssetPath);
    if (track.videoAssetPath) await removeAsset(track.videoAssetPath);
    data.lockIn.audio.tracks = data.lockIn.audio.tracks.filter((t) => t.id !== trackId);
    for (const p of data.lockIn.audio.playlists || []) {
      if (!p.system) p.trackIds = (p.trackIds || []).filter((t) => t !== trackId);
    }
    syncAudioStateAndCollections();
  }

  /**
   * Apply an image field the UI sent: a data: URL is written as a file,
   * an empty value clears it, anything else (our own asset URL) is kept.
   */
  async function applyImageField(value, currentRel, rel) {
    const v = String(value || "").trim();
    if (v.startsWith("data:")) {
      await invoke("lk_write_data_url", { rel, dataUrl: v });
      bump(rel);
      return rel;
    }
    if (!v) {
      if (currentRel) await removeAsset(currentRel);
      return "";
    }
    return currentRel;
  }

  async function setAppProductivityRule(goalId, appName, status) {
    ensureGoalExists(goalId);
    const name = String(appName || "").trim();
    if (!name) throw new Error("App name cannot be empty.");
    if (!data.appRules || typeof data.appRules !== "object") data.appRules = {};
    if (!data.appRules[goalId]) data.appRules[goalId] = {};
    if (status === "productive" || status === "unproductive") data.appRules[goalId][name] = status;
    else delete data.appRules[goalId][name];
    await commit("appRules");
  }

  async function pickSquareImage(title) {
    const src = firstPath(await dialogOpen({ title, multiple: false, directory: false, filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg"] }] }));
    if (!src) return null;
    return { imageDataUrl: await invoke("lk_square_image", { src }), imageName: basename(src) };
  }

  async function chooseAudio(title, multiple) {
    const r = await dialogOpen({ title, multiple, directory: false, filters: [{ name: "Audio", extensions: AUDIO_EXTS }] });
    if (!r) return [];
    return Array.isArray(r) ? r : [r];
  }

  function backupDataSnapshot(includeAssets) {
    const snap = clone(data);
    if (includeAssets) return snap;
    snap.goals = snap.goals.map((g) => ({ ...g, imageDataUrl: "", imageAssetPath: "", imageName: "" }));
    snap.lockIn.audio = {
      ...snap.lockIn.audio,
      tracks: [],
      playlists: snap.lockIn.audio.playlists.map((p) => ({ ...p, imageDataUrl: "", imageAssetPath: "", trackIds: [] })),
      activeTrackId: "", activePlaylistId: OFFLINE_PLAYLIST, currentTimeSeconds: 0, isPlaying: false
    };
    snap.lockIn.bell = { ...snap.lockIn.bell, fileName: "", assetPath: "", fileUrl: "" };
    snap.settings.wallpaperImageDataUrl = "";
    snap.settings.wallpaperImageName = "";
    snap.settings.wallpaperAssetPath = "";
    for (const k of APPEARANCE_MODE_KEYS) {
      snap.settings.appearanceModes[k] = { ...(snap.settings.appearanceModes[k] || makeDefaultAppearanceSettings()), wallpaperImageDataUrl: "", wallpaperImageName: "", wallpaperAssetPath: "" };
    }
    return snap;
  }

  // ───────────────────────── handlers (registerIpc) ─────────────────────────
  const H = {};

  H.getState = async () => ({});
  H.saveNow = async () => ({ savedAt: await invoke("lk_save_now") });
  H.windowAction = async (action) => invoke("lk_window_action", { action: String(action || "") });
  H.openExternal = async (url) => {
    await invoke("lk_open_external", { url: String(url || "") });
    return {};
  };
  H.revealForTimerCompletion = async (view = "lockin") => {
    await invoke("lk_reveal", { view });
    return {};
  };

  // modes (Rust is the source of truth; mirror locally for the returned state)
  H.setLockinMode = async (enabled) => {
    data.lockinMode = Boolean(enabled);
    data.modeSwitchTimer = makeDefaultModeSwitchTimer();
    await invoke("lk_set_mode", { enabled: Boolean(enabled) });
  };
  H.startModeSwitchTimer = async (targetMode, durationSeconds) => {
    const target = appearanceModeKey(targetMode);
    const secs = Math.max(1, Math.ceil(Number(durationSeconds) || 0));
    const now = new Date();
    data.lockinMode = target === "lockin";
    data.modeSwitchTimer = {
      active: true, targetMode: target, revertMode: target === "lockin" ? "normal" : "lockin", durationSeconds: secs,
      startedAt: now.toISOString(), endsAt: new Date(now.getTime() + secs * 1000).toISOString()
    };
    await invoke("lk_start_mode_timer", { target, seconds: secs });
    return {};
  };
  H.cancelModeSwitchTimer = async () => {
    data.modeSwitchTimer = makeDefaultModeSwitchTimer();
    await invoke("lk_cancel_mode_timer");
    return {};
  };

  // goals
  H.setActiveGoal = async (goalId) => {
    ensureGoalExists(goalId);
    data.activeGoalId = goalId;
    await commit("activeGoalId");
    return {};
  };
  H.createGoal = async (name) => {
    const clean = String(name || "").trim();
    if (!clean) throw new Error("Goal name cannot be empty.");
    const goal = { id: createId("goal"), name: clean, icon: goalIcons[data.goals.length % goalIcons.length], color: randomGoalColor(), imageDataUrl: "", imageAssetPath: "", createdAt: new Date().toISOString() };
    data.goals.push(goal);
    data.activeGoalId = goal.id;
    await commit("goals", "activeGoalId");
    return { goal };
  };
  H.deleteGoal = async (goalId) => {
    const goal = ensureGoalExists(goalId);
    if (data.goals.length <= 1) throw new Error("Keep at least one project in lockin'.");
    const removedIndex = data.goals.findIndex((g) => g.id === goalId);
    if (goal.imageAssetPath) await removeAsset(goal.imageAssetPath);
    data.goals = data.goals.filter((g) => g.id !== goalId);
    data.tasks = data.tasks.filter((t) => t.goalId !== goalId);
    data.usageSegments = data.usageSegments.filter((s) => s.goalId !== goalId);
    data.usageMonthly = data.usageMonthly.filter((e) => e.goalId !== goalId);
    if (data.appRules && data.appRules[goalId]) delete data.appRules[goalId];
    if (data.activeGoalId === goalId) data.activeGoalId = data.goals[Math.min(removedIndex, data.goals.length - 1)].id;
    await commit("goals", "tasks", "appRules", "activeGoalId");
    await invoke("lk_purge_goal_usage", { goalId });
    return {};
  };
  H.moveGoal = async (goalId, direction) => {
    ensureGoalExists(goalId);
    const i = data.goals.findIndex((g) => g.id === goalId);
    const off = direction === "up" ? -1 : direction === "down" ? 1 : 0;
    const j = i + off;
    if (!off || j < 0 || j >= data.goals.length) return {};
    const [g] = data.goals.splice(i, 1);
    data.goals.splice(j, 0, g);
    await commit("goals");
    return {};
  };
  H.updateGoal = async (goalId, updates = {}) => {
    const goal = ensureGoalExists(goalId);
    const u = updates && typeof updates === "object" ? updates : {};
    if (has(u, "name")) {
      const n = String(u.name || "").trim();
      if (!n) throw new Error("Goal name cannot be empty.");
      goal.name = n;
    }
    if (has(u, "imageDataUrl")) goal.imageAssetPath = await applyImageField(u.imageDataUrl, goal.imageAssetPath, goalAssetPath(goal.id));
    if (has(u, "imageName")) goal.imageName = String(u.imageName || "").trim();
    goal.imageDataUrl = "";
    await commit("goals");
    return { goal: publicState().goals.find((g) => g.id === goalId) };
  };
  H.pickGoalImage = async () => (await pickSquareImage("Choose goal image")) || {};
  H.pickAudioPlaylistImage = H.pickGoalImage;
  H.chooseGoalImage = async (goalId) => {
    const goal = ensureGoalExists(goalId);
    const picked = await pickSquareImage(`Choose image for ${goal.name}`);
    if (!picked) return {};
    goal.imageAssetPath = await applyImageField(picked.imageDataUrl, goal.imageAssetPath, goalAssetPath(goal.id));
    goal.imageName = picked.imageName;
    await commit("goals");
    return { goal: publicState().goals.find((g) => g.id === goalId) };
  };

  // tasks
  H.createTask = async (task) => {
    const title = String(task && task.title ? task.title : "").trim();
    if (!title) throw new Error("Task title cannot be empty.");
    const goalId = (task && task.goalId) || data.activeGoalId;
    ensureGoalExists(goalId);
    const created = {
      id: createId("task"), goalId, title, notes: String((task && task.notes) || ""), dueDate: (task && task.dueDate) || localDateKey(),
      status: "open", priority: (task && task.priority) || "medium", createdAt: new Date().toISOString(), completedAt: null
    };
    data.tasks.push(created);
    await commit("tasks");
    return { task: created };
  };
  H.updateTask = async (taskId, updates) => {
    const task = ensureTaskExists(taskId);
    for (const k of ["title", "notes", "dueDate", "priority", "status"]) if (has(updates, k)) task[k] = updates[k];
    if (updates && updates.status === "done" && !task.completedAt) task.completedAt = new Date().toISOString();
    if (updates && updates.status !== "done") task.completedAt = null;
    await commit("tasks");
    return { task };
  };
  H.deleteTask = async (taskId) => {
    data.tasks = data.tasks.filter((t) => t.id !== taskId);
    await commit("tasks");
    return {};
  };
  H.clearDoneTasks = async (goalId) => {
    ensureGoalExists(goalId);
    data.tasks = data.tasks.filter((t) => t.goalId !== goalId || t.status !== "done");
    await commit("tasks");
    return {};
  };

  // rules + locks
  H.setAppProductivity = async (goalId, appName, status) => {
    await setAppProductivityRule(goalId, appName, status);
  };
  H.showAppContextMenu = async (goalId, appName, position = {}) => {
    ensureGoalExists(goalId);
    const name = String(appName || "").trim();
    if (!name) throw new Error("App name cannot be empty.");
    const status = (data.appRules && data.appRules[goalId] && data.appRules[goalId][name]) || "neutral";
    const x = Number.isFinite(position && position.x) ? position.x : null;
    const y = Number.isFinite(position && position.y) ? position.y : null;
    await invoke("lk_app_menu", { goalId, appName: name, status, x, y });
    return {};
  };
  H.addCustomLock = async (lock) => {
    if (!Array.isArray(data.customLocks)) data.customLocks = [];
    data.customLocks.push(lock);
    data.customLocks.sort((a, b) => String(a.appName || "").localeCompare(String(b.appName || "")));
    await commit("customLocks");
  };
  H.removeCustomLock = async (id) => {
    if (!Array.isArray(data.customLocks)) data.customLocks = [];
    data.customLocks = data.customLocks.filter((l) => l.id !== id);
    await commit("customLocks");
    return {};
  };

  // settings + appearance
  H.updateSettings = async (updates) => {
    const u = updates && typeof updates === "object" ? updates : {};
    const mode = appearanceModeKey(u.appearanceMode || activeAppearanceModeKey(data));
    const appearanceUpdates = {};
    for (const key of APPEARANCE_SETTING_KEYS) if (has(u, key)) appearanceUpdates[key] = u[key];
    if (u.appearanceUpdates && typeof u.appearanceUpdates === "object") {
      for (const [k, v] of Object.entries(u.appearanceUpdates)) if (APPEARANCE_SETTING_KEYS.includes(k)) appearanceUpdates[k] = v;
    }
    if (has(appearanceUpdates, "wallpaperImageDataUrl")) {
      const current = (data.settings.appearanceModes && data.settings.appearanceModes[mode]) || {};
      const v = String(appearanceUpdates.wallpaperImageDataUrl || "").trim();
      if (v.startsWith("data:")) {
        const rel = `assets/wallpaper-${mode}.png`;
        await invoke("lk_write_data_url", { rel, dataUrl: v });
        bump(rel);
        appearanceUpdates.wallpaperAssetPath = rel;
      } else if (!v) {
        if (current.wallpaperAssetPath) await removeAsset(current.wallpaperAssetPath);
        appearanceUpdates.wallpaperAssetPath = "";
      }
      delete appearanceUpdates.wallpaperImageDataUrl;
    }
    delete appearanceUpdates.wallpaperAssetPath_; // (no-op guard)
    if (Object.keys(appearanceUpdates).length) updateAppearanceModeSettings(data.settings, mode, appearanceUpdates);
    const allowed = ["fontScale", "alertEnabled", "alertMessage", "alertStopButtonLabel", "autoSaveIntervalSeconds", "trackingIntervalSeconds", "topAppsLimit", "autoStartTracking", "launchAtLogin", "minimizeToTrayOnClose", "weekStartsOn", "lowMemoryMode", "enableCaching"];
    for (const key of allowed) {
      if (!has(u, key)) continue;
      const v = u[key];
      if (key === "autoSaveIntervalSeconds") data.settings[key] = Math.max(5, Math.min(300, Number(v) || 15));
      else if (key === "topAppsLimit") data.settings[key] = [10, 25, 50, 100, 250].includes(Number(v)) ? Number(v) : 25;
      else if (key === "alertEnabled" || key === "launchAtLogin" || key === "minimizeToTrayOnClose") data.settings[key] = Boolean(v);
      else if (key === "alertMessage") data.settings[key] = String(v || "").slice(0, 240);
      else if (key === "alertStopButtonLabel") data.settings[key] = String(v || "").trim().slice(0, 48) || "Stop sound";
      else data.settings[key] = v;
    }
    syncActiveAppearanceSettings(data);
    await commit("settings");
    return {};
  };
  H.chooseBackgroundImage = async (modeKey) => {
    const mode = appearanceModeKey(modeKey || activeAppearanceModeKey(data));
    const src = firstPath(await dialogOpen({
      title: "Choose lockin' wallpaper (image or live video)",
      multiple: false,
      directory: false,
      filters: [
        { name: "Images & videos", extensions: [...IMAGE_EXTS, ...VIDEO_EXTS] },
        { name: "Live wallpaper (video)", extensions: VIDEO_EXTS },
        { name: "Images", extensions: IMAGE_EXTS }
      ]
    }));
    if (!src) return {};
    return importWallpaper(mode, src);
  };
  /** Wallpaper from a file path (drag and drop onto the wallpaper zone). */
  H.setWallpaperFromPath = async (modeKey, src) => {
    const mode = appearanceModeKey(modeKey || activeAppearanceModeKey(data));
    const ext = String(src || "").split(".").pop().toLowerCase();
    if (!IMAGE_EXTS.includes(ext) && !VIDEO_EXTS.includes(ext)) throw new Error("Drop an image (PNG, JPG, WebP, HEIC) or a video (MP4, MOV, WebM).");
    return importWallpaper(mode, src);
  };
  async function importWallpaper(mode, src) {
    const r = await invoke("lk_import_wallpaper", { src, mode });
    bump(r.rel);
    updateAppearanceModeSettings(data.settings, mode, { wallpaperAssetPath: r.rel, wallpaperImageName: r.name, wallpaperImageDataUrl: "" });
    syncActiveAppearanceSettings(data);
    await commit("settings");
    return {};
  }
  H.exportAppearancePreset = async (modeKey, vizSettings) => {
    const mode = appearanceModeKey(modeKey || activeAppearanceModeKey(data));
    const path = await dialogSave({
      title: `Export ${mode === "lockin" ? "Lock-in" : "Normal"} theme preset`,
      defaultPath: await invoke("lk_documents_path", { name: `lockin-${mode}-theme-${timestamp()}.zip` }),
      filters: [{ name: "Zip preset", extensions: ["zip"] }]
    });
    if (!path) return {};
    const appearance = normalizeAppearanceSettings((data.settings.appearanceModes && data.settings.appearanceModes[mode]) || makeDefaultAppearanceSettings(), makeDefaultAppearanceSettings());
    let viz = {};
    try { viz = JSON.parse(JSON.stringify(vizSettings || {})); } catch (_e) { viz = {}; }
    const payload = {
      app: "lockin", type: "appearance-preset", version: 1, createdAt: new Date().toISOString(),
      appearance: { ...appearance, theme: "custom", wallpaperImageDataUrl: "", wallpaperAssetPath: "" },
      vizSettings: viz
    };
    return invoke("lk_write_preset", { path, mode, payload, wallpaperRel: appearance.wallpaperAssetPath || null });
  };
  H.importAppearancePreset = async (modeKey) => {
    const mode = appearanceModeKey(modeKey || activeAppearanceModeKey(data));
    const path = firstPath(await dialogOpen({ title: `Import ${mode === "lockin" ? "Lock-in" : "Normal"} theme preset`, multiple: false, directory: false, filters: [{ name: "Zip preset", extensions: ["zip"] }] }));
    if (!path) return {};
    const r = await invoke("lk_read_preset", { path, mode });
    const c = r.payload;
    if (!c || typeof c !== "object") throw new Error("That preset archive is not valid.");
    if (String(c.app || "").trim().toLowerCase() !== "lockin") throw new Error("That preset archive was not created by lockin'.");
    if (String(c.type || "").trim() !== "appearance-preset") throw new Error("That zip does not contain a lockin' appearance preset.");
    if (!c.appearance || typeof c.appearance !== "object") throw new Error("That preset archive is missing appearance data.");
    const a = normalizeAppearanceSettings(c.appearance, makeDefaultAppearanceSettings());
    const upd = {
      ...a, theme: "custom",
      accent: normalizeHexColor(a.accent || a.primaryColor, "#42d392"),
      primaryColor: normalizeHexColor(a.primaryColor || a.accent, "#42d392"),
      secondaryColor: normalizeHexColor(a.secondaryColor, "#5bc0eb"),
      wallpaperImageDataUrl: "", wallpaperImageName: "", wallpaperAssetPath: ""
    };
    if (r.wallpaperRel) {
      upd.wallpaperAssetPath = r.wallpaperRel;
      upd.wallpaperImageName = r.wallpaperName;
      bump(r.wallpaperRel);
    }
    updateAppearanceModeSettings(data.settings, mode, upd);
    syncActiveAppearanceSettings(data);
    await commit("settings");
    let viz = {};
    try { viz = JSON.parse(JSON.stringify(c.vizSettings || {})); } catch (_e) { viz = {}; }
    return { importedPath: path, vizSettings: viz };
  };

  // storage folder + backups
  async function reload() {
    await loadFromRust();
    broadcastState();
  }
  H.chooseStorageDirectory = async () => {
    const dir = firstPath(await dialogOpen({ title: "Choose lockin' data folder", directory: true, multiple: false, defaultPath: storageDirectory }));
    if (!dir) return {};
    const r = await invoke("lk_set_storage_dir", { path: dir });
    await reload();
    return r;
  };
  H.refreshStorageDirectoryData = async () => {
    const r = await invoke("lk_refresh_storage");
    await reload();
    return r;
  };
  async function createBackup(includeAssets) {
    await invoke("lk_save_now");
    const type = includeAssets ? "full" : "data";
    const path = await dialogSave({
      title: includeAssets ? "Create full lockin' backup" : "Back up lockin' data",
      defaultPath: await invoke("lk_documents_path", { name: `lockin-${type}-backup-${timestamp()}.zip` }),
      filters: [{ name: "Zip backup", extensions: ["zip"] }]
    });
    if (!path) return {};
    return invoke("lk_write_backup", { path, includeAssets, data: backupDataSnapshot(includeAssets) });
  }
  // ── automatic daily backups (services/backup.rs writes + prunes the zips) ──
  const AUTO_BACKUP_DEFAULTS = { enabled: true, folder: "", keep: 7, includeAssets: false, lastAt: "", lastPath: "", lastError: "" };
  let backupDefaultDir = "";
  function autoBackupSettings() {
    const cur = data.settings.autoBackup && typeof data.settings.autoBackup === "object" ? data.settings.autoBackup : {};
    const a = { ...AUTO_BACKUP_DEFAULTS, ...cur };
    a.enabled = Boolean(a.enabled);
    a.includeAssets = Boolean(a.includeAssets);
    a.keep = Math.max(1, Math.min(60, Math.round(Number(a.keep) || 7)));
    a.folder = String(a.folder || "");
    return a;
  }
  async function autoBackupFolder(a) {
    if (a.folder) return a.folder;
    if (!backupDefaultDir) backupDefaultDir = await invoke("lk_backup_default_dir");
    return backupDefaultDir;
  }
  const sameLocalDay = (iso, d = new Date()) => { const t = new Date(iso); return !isNaN(t) && localDateKey(t) === localDateKey(d); };
  H.getAutoBackup = async () => {
    const a = autoBackupSettings();
    const folder = await autoBackupFolder(a);
    const backups = folder ? await invoke("lk_backup_list", { folder }) : [];
    return { autoBackup: { ...a, folderResolved: folder, isDefaultFolder: !a.folder, backups } };
  };
  H.updateAutoBackup = async (updates = {}) => {
    const next = { ...autoBackupSettings() };
    for (const k of ["enabled", "includeAssets", "keep", "folder"]) if (has(updates, k)) next[k] = updates[k];
    data.settings.autoBackup = next;
    data.settings.autoBackup = autoBackupSettings();
    await commit("settings");
    return H.getAutoBackup();
  };
  H.chooseAutoBackupFolder = async () => {
    const a = autoBackupSettings();
    const dir = firstPath(await dialogOpen({ title: "Choose a folder for daily backups", directory: true, multiple: false, defaultPath: await autoBackupFolder(a) }));
    if (!dir) return H.getAutoBackup();
    return H.updateAutoBackup({ folder: dir });
  };
  /** `{ ifDue: true }`: only when enabled and nothing was saved today. */
  H.runAutoBackup = async ({ ifDue = false } = {}) => {
    const a = autoBackupSettings();
    if (ifDue && (!a.enabled || sameLocalDay(a.lastAt))) return { skipped: true };
    const folder = await autoBackupFolder(a);
    try {
      const r = await invoke("lk_auto_backup", { folder, keep: a.keep, includeAssets: a.includeAssets, data: backupDataSnapshot(a.includeAssets) });
      data.settings.autoBackup = { ...a, lastAt: new Date().toISOString(), lastPath: r.path || "", lastError: "" };
      await commitQuiet("settings");
      return { backup: r };
    } catch (e) {
      data.settings.autoBackup = { ...a, lastError: cleanError(e) };
      await commitQuiet("settings");
      throw e;
    }
  };
  H.revealPath = async (path) => { await invoke("lk_reveal_path", { path: String(path || "") }); return {}; };
  H.createFullBackup = () => createBackup(true);
  H.createDataBackup = () => createBackup(false);
  H.syncDataBackup = async () => {
    const path = firstPath(await dialogOpen({ title: "Sync lockin' data from backup", multiple: false, directory: false, filters: [{ name: "Zip backup", extensions: ["zip"] }] }));
    if (!path) return {};
    const r = await invoke("lk_read_backup", { path });
    const mode = { lockinMode: data.lockinMode, modeSwitchTimer: data.modeSwitchTimer };
    data = normalizeData(r.data);
    Object.assign(data, mode);
    refreshLockInTimerState();
    await invoke("lk_replace", { data, keepUsage: false });
    return { syncedPath: path };
  };

  // focus music
  function maybeAttachTrackToPlaylist(trackId, playlistId) {
    if (!playlistId || isSystemAudioPlaylist(playlistId)) return;
    const p = ensureAudioPlaylistExists(playlistId);
    if (!p.system && !p.trackIds.includes(trackId)) p.trackIds.push(trackId);
  }
  H.chooseAudioFiles = async (targetPlaylistId = "") => {
    const paths = await chooseAudio("Choose music for lockin'", true);
    if (!paths.length) return {};
    for (const src of paths) {
      const fileName = basename(src);
      const id = createId("track");
      const assetPath = audioTrackAssetPath(id, fileName);
      await invoke("lk_import_file", { src, rel: assetPath });
      data.lockIn.audio.tracks.push({
        id, name: stripExt(fileName) || fileName, fileName, sourceType: "offline", sourceUrl: "", videoId: "", playlistSourceId: "",
        thumbnailUrl: "", assetPath, durationSeconds: 0, fileUrl: "", createdAt: new Date().toISOString()
      });
      maybeAttachTrackToPlaylist(id, targetPlaylistId);
    }
    syncAudioStateAndCollections();
    if (targetPlaylistId && data.lockIn.audio.playlists.some((p) => p.id === targetPlaylistId)) data.lockIn.audio.activePlaylistId = targetPlaylistId;
    await commit("lockIn");
    return {};
  };
  // YouTube link → audio file (yt-dlp in Rust). Same track shape as "Add music".
  const ytVideoId = (u) => {
    const m = String(u || "").match(/(?:youtu\.be\/|[?&]v=|\/shorts\/|\/live\/|\/embed\/)([A-Za-z0-9_-]{11})/);
    return m ? m[1] : "";
  };
  H.youtubeStatus = async () => ({ yt: await invoke("lk_youtube_status") });
  H.ytdlpCheck = async () => ({ info: await invoke("lk_ytdlp_check") });
  H.ytdlpUpdate = async () => ({ result: await invoke("lk_ytdlp_update") });
  H.cancelYouTubeAudio = async (job) => { await invoke("lk_youtube_cancel", { job: String(job || "") }); return {}; };
  // opts.video: also download the video; it becomes the wallpaper while the song plays.
  H.importYouTubeAudio = async (url, playlistId = "", job = "", opts = {}) => {
    const clean = String(url || "").trim();
    const withVideo = Boolean(opts && opts.video);
    if (!/^https?:\/\//i.test(clean)) throw new Error("Paste a full YouTube link (https://…).");
    const vid = ytVideoId(clean);
    if (!vid && /[?&]list=/.test(clean)) throw new Error("That is a playlist link. Paste a link to one song.");
    const target = playlistId || data.lockIn.audio.activePlaylistId || OFFLINE_PLAYLIST;
    const dupe = vid && data.lockIn.audio.tracks.find((t) => t.videoId === vid && t.assetPath);
    if (dupe) {
      // Already in the library: fetch only the video if it was asked for and is missing.
      let videoAdded = false, videoError = "";
      if (withVideo && !dupe.videoAssetPath) {
        const r = await invoke("lk_youtube_audio", { job: String(job || dupe.id), url: clean, id: dupe.id, audio: false, video: true });
        if (r.videoFile) { dupe.videoAssetPath = `assets/videos/${r.videoFile}`; dupe.videoHasAudio = false; delete dupe.videoMergeError; bump(dupe.videoAssetPath); videoAdded = true; }
        else videoError = r.videoError || "";
      }
      maybeAttachTrackToPlaylist(dupe.id, target);
      syncAudioStateAndCollections();
      await commit("lockIn");
      if (videoAdded) await H.mergeTrackAV(dupe.id);
      return { track: { id: dupe.id, name: dupe.name }, duplicate: true, videoAdded, videoError };
    }
    const id = createId("track");
    const r = await invoke("lk_youtube_audio", { job: String(job || id), url: clean, id, audio: true, video: withVideo });
    const fileName = r.fileName || `${id}.m4a`;
    const name = String(r.title || "").trim() || "YouTube track";
    const thumbAssetPath = r.thumbFile ? `assets/thumbs/${r.thumbFile}` : "";
    const videoAssetPath = r.videoFile ? `assets/videos/${r.videoFile}` : "";
    bump(thumbAssetPath); bump(videoAssetPath);
    data.lockIn.audio.tracks.push({
      id, name, fileName, sourceType: "offline", sourceUrl: clean, videoId: String(r.videoId || vid || ""), playlistSourceId: "",
      thumbnailUrl: String(r.thumbnail || ""), thumbAssetPath, videoAssetPath,
      assetPath: `assets/audio/${fileName}`, durationSeconds: Math.round(Number(r.duration) || 0),
      fileUrl: "", createdAt: new Date().toISOString()
    });
    maybeAttachTrackToPlaylist(id, target);
    syncAudioStateAndCollections();
    await commit("lockIn");
    if (videoAssetPath) await H.mergeTrackAV(id);
    return { track: { id, name, uploader: r.uploader || "", duration: r.duration || 0 }, video: Boolean(videoAssetPath), videoError: r.videoError || "", videoHeight: r.videoHeight || 0 };
  };
  // ── song cover + song video (right-click a song) ──
  H.setTrackThumbnail = async (trackId) => {
    const t = ensureAudioTrackExists(trackId);
    const picked = await pickSquareImage(`Choose a cover for ${t.name}`);
    if (!picked) return { cancelled: true };
    const rel = `assets/thumbs/${t.id}.png`;
    if (t.thumbAssetPath && t.thumbAssetPath !== rel) await removeAsset(t.thumbAssetPath);
    await invoke("lk_write_data_url", { rel, dataUrl: picked.imageDataUrl });
    bump(rel);
    t.thumbAssetPath = rel;
    await commit("lockIn");
    return {};
  };
  // Songs added before covers were saved: fetch the YouTube cover once.
  H.fetchTrackCover = async (trackId) => {
    const t = ensureAudioTrackExists(trackId);
    if (t.thumbAssetPath || !t.videoId) return { skipped: true };
    const rel = `assets/thumbs/${t.id}.jpg`;
    await invoke("lk_fetch_cover", { url: `https://i.ytimg.com/vi/${t.videoId}/hqdefault.jpg`, rel });
    bump(rel);
    t.thumbAssetPath = rel;
    await commit("lockIn");
    return {};
  };
  H.clearTrackThumbnail = async (trackId) => {
    const t = ensureAudioTrackExists(trackId);
    if (t.thumbAssetPath) await removeAsset(t.thumbAssetPath);
    t.thumbAssetPath = "";
    await commit("lockIn");
    return {};
  };
  // One file per song (music-engine.js): a song with a video plays the video file
  // with the song's sound merged in, so the player, seek bar, arrow keys and the
  // visualiser all follow one clock. Without a merged video it plays its audio file.
  function playUrl(t) {
    if (t.sourceType === "direct") return String(t.sourceUrl || "");
    // Battery Saver and Song video Off play the sound-only file when there is one (no video decoding)
    if (t.videoHasAudio && t.videoAssetPath && !((window.__lkPower === "saver" || localStorage.getItem("lockin-song-video") === "off") && t.assetPath)) return mediaUrl(t.videoAssetPath);
    return t.assetPath ? mediaUrl(t.assetPath) : "";
  }
  window.__lkPlayUrl = playUrl;
  // The song's own audio file, which the visualiser decodes (viz-cava.js). A merged
  // video keeps its audio file next to it, so this is never the big video.
  window.__lkAudioState = () => (data && data.lockIn && data.lockIn.audio) || null;
  window.__lkTrackAudioUrl = (id) => {
    const t = data && data.lockIn && data.lockIn.audio.tracks.find((x) => x.id === id);
    if (!t) return "";
    if (t.sourceType === "direct") return String(t.sourceUrl || "");
    return t.assetPath ? mediaUrl(t.assetPath) : playUrl(t);
  };
  const merging = new Set();
  // Put the song's sound into its video (Rust lk_merge_av, ffmpeg copy, ~1–2 s).
  H.mergeTrackAV = async (trackId) => {
    const t = data.lockIn.audio.tracks.find((x) => x.id === trackId);
    if (!t || t.videoHasAudio || !t.videoAssetPath || !t.assetPath || merging.has(t.id)) return { skipped: true };
    const v = t.videoAssetPath.replace(/^assets\/videos\//, ""), a = t.assetPath.replace(/^assets\/audio\//, "");
    if (v.includes("/") || a.includes("/")) return { skipped: true };
    merging.add(t.id);
    try {
      const name = await invoke("lk_merge_av", { video: v, audio: a });
      const rel = `assets/videos/${name}`;
      if (rel !== t.videoAssetPath) await removeAsset(t.videoAssetPath);
      bump(rel);
      t.videoAssetPath = rel;
      t.videoHasAudio = true;
      // the playing song switches file: carry on from where it is, not from the last save
      const eng = window.__lkEngine && window.__lkEngine.el;
      if (eng && data.lockIn.audio.activeTrackId === t.id) data.lockIn.audio.currentTimeSeconds = eng.currentTime || 0;
      await commit("lockIn");
      return { merged: name };
    } catch (e) {
      console.warn("[music] merge failed", t.id, e);
      t.videoMergeError = String(e && e.message || e);
      return { error: t.videoMergeError };
    } finally { merging.delete(t.id); }
  };
  // Older songs with a separate video get merged once, in the background, one at a time.
  H.mergeAllTrackAV = async () => {
    for (const t of data.lockIn.audio.tracks.slice()) {
      if (t.videoAssetPath && !t.videoHasAudio && t.assetPath && !t.videoMergeError) await H.mergeTrackAV(t.id);
    }
  };
  async function importTrackVideo(t, src) {
    const ext = String(src || "").split(".").pop().toLowerCase();
    if (!VIDEO_EXTS.includes(ext)) throw new Error("Choose a video (MP4, MOV, M4V or WebM).");
    const rel = `assets/videos/${t.id}.${ext}`;
    if (t.videoAssetPath && t.videoAssetPath !== rel) await removeAsset(t.videoAssetPath);
    await invoke("lk_import_file", { src, rel });
    bump(rel);
    t.videoAssetPath = rel;
    t.videoHasAudio = false; delete t.videoMergeError;
    await commit("lockIn");
    await H.mergeTrackAV(t.id);
    return {};
  }
  H.setTrackVideo = async (trackId) => {
    const t = ensureAudioTrackExists(trackId);
    const src = firstPath(await dialogOpen({ title: `Choose a video for ${t.name}`, multiple: false, directory: false, filters: [{ name: "Videos", extensions: VIDEO_EXTS }] }));
    if (!src) return { cancelled: true };
    return importTrackVideo(t, src);
  };
  H.setTrackVideoFromPath = async (trackId, src) => importTrackVideo(ensureAudioTrackExists(trackId), src);
  H.clearTrackVideo = async (trackId) => {
    const t = ensureAudioTrackExists(trackId);
    if (t.videoAssetPath) await removeAsset(t.videoAssetPath);
    t.videoAssetPath = "";
    t.videoHasAudio = false; delete t.videoMergeError;
    await commit("lockIn");
    return {};
  };
  H.addOnlineAudioSource = async (url, playlistId = "") => {
    const clean = String(url || "").trim();
    if (!/^https?:\/\//i.test(clean)) throw new Error("Paste a direct http(s) link to an audio file.");
    if (/youtu\.?be/i.test(clean)) throw new Error("YouTube links are not supported. Use a direct audio file link or add files from your Mac.");
    const id = createId("track");
    const name = decodeURIComponent(basename(clean.split(/[?#]/)[0])) || "Online track";
    data.lockIn.audio.tracks.push({
      id, name: stripExt(name) || name, fileName: name, sourceType: "direct", sourceUrl: clean, videoId: "", playlistSourceId: "",
      thumbnailUrl: "", assetPath: "", durationSeconds: 0, fileUrl: clean, createdAt: new Date().toISOString()
    });
    maybeAttachTrackToPlaylist(id, playlistId);
    syncAudioStateAndCollections();
    await commit("lockIn");
    return {};
  };
  H.removeAudioTrack = async (trackId, playlistId = "") => {
    if (playlistId) {
      const p = ensureAudioPlaylistExists(playlistId);
      if (p.system) await removeAudioTrackCompletely(trackId);
      else {
        p.trackIds = (p.trackIds || []).filter((t) => t !== trackId);
        // Fix: removing a track from a custom playlist keeps the file when it
        // is still in the offline library (the original deleted it entirely).
        syncAudioStateAndCollections();
      }
    } else {
      await removeAudioTrackCompletely(trackId);
    }
    await commit("lockIn");
    return {};
  };
  H.updateAudio = async (updates = {}) => {
    window.__lkAudioRev = (window.__lkAudioRev || 0) + 1; // music-engine.js waits for this after "ended"
    const audio = data.lockIn.audio;
    const prev = audio.activeTrackId;
    if (has(updates, "activePlaylistId")) {
      const id = String(updates.activePlaylistId || "");
      if (audio.playlists.some((p) => p.id === id)) audio.activePlaylistId = id;
    }
    if (has(updates, "activeTrackId")) {
      const id = String(updates.activeTrackId || "");
      const pl = audio.playlists.find((p) => p.id === audio.activePlaylistId);
      audio.activeTrackId = id && audio.tracks.some((t) => t.id === id) && pl && pl.trackIds && pl.trackIds.includes(id) ? id : "";
      if (audio.activeTrackId !== prev && !has(updates, "currentTimeSeconds")) audio.currentTimeSeconds = 0;
    }
    if (has(updates, "volume")) audio.volume = Math.max(0, Math.min(1, Number(updates.volume) || 0));
    if (has(updates, "loopMode")) audio.loopMode = ["off", "playlist", "shuffle", "track"].includes(updates.loopMode) ? updates.loopMode : "off";
    if (has(updates, "currentTimeSeconds")) audio.currentTimeSeconds = Math.max(0, Number(updates.currentTimeSeconds) || 0);
    if (has(updates, "isPlaying")) audio.isPlaying = Boolean(updates.isPlaying) && Boolean(audio.activeTrackId);
    syncAudioStateAndCollections();
    const positionOnly = Object.keys(updates).every((k) => k === "currentTimeSeconds");
    await (positionOnly ? commitQuiet("lockIn") : commit("lockIn"));
    return {};
  };
  H.updateAudioTrack = async (trackId, updates = {}) => {
    const t = ensureAudioTrackExists(trackId);
    if (has(updates, "durationSeconds")) t.durationSeconds = Math.max(0, Math.round(Number(updates.durationSeconds) || 0));
    if (has(updates, "name")) {
      const n = String(updates.name || "").trim();
      if (n) t.name = n;
    }
    if (has(updates, "thumbnailUrl")) t.thumbnailUrl = String(updates.thumbnailUrl || "").trim();
    await commit("lockIn");
    return {};
  };
  H.reorderAudioTracks = async (playlistId, ordered = []) => {
    const p = ensureAudioPlaylistExists(playlistId);
    const current = p.trackIds || [];
    if (!Array.isArray(ordered) || ordered.length !== current.length) throw new Error("The playlist order could not be updated.");
    const next = [];
    for (const id of ordered) {
      const s = String(id || "");
      if (!current.includes(s)) throw new Error("The playlist order contained an unknown track.");
      next.push(s);
    }
    p.trackIds = next;
    syncAudioStateAndCollections();
    await commit("lockIn");
    return {};
  };
  H.createAudioPlaylist = async (name) => {
    const playlist = { id: createId("playlist"), name: sanitizePlaylistName(name), kind: "custom", system: false, imageDataUrl: "", imageAssetPath: "", createdAt: new Date().toISOString(), trackIds: [] };
    data.lockIn.audio.playlists.push(playlist);
    syncAudioStateAndCollections();
    data.lockIn.audio.activePlaylistId = playlist.id;
    await commit("lockIn");
    return { playlist };
  };
  H.updateAudioPlaylist = async (playlistId, updates = {}) => {
    const p = ensureAudioPlaylistExists(playlistId);
    if (p.system) throw new Error("The built-in playlists cannot be edited.");
    const u = updates && typeof updates === "object" ? updates : {};
    const previous = new Set(p.trackIds || []);
    if (has(u, "name")) p.name = sanitizePlaylistName(u.name, p.name || "Playlist");
    if (has(u, "imageDataUrl")) p.imageAssetPath = await applyImageField(u.imageDataUrl, p.imageAssetPath, audioPlaylistAssetPath(p.id));
    p.imageDataUrl = "";
    if (has(u, "trackIds")) {
      const valid = new Set(data.lockIn.audio.tracks.map((t) => t.id));
      p.trackIds = Array.from(new Set((Array.isArray(u.trackIds) ? u.trackIds : []).map((t) => String(t || "").trim()).filter((t) => valid.has(t))));
    }
    // Tracks dropped from a playlist stay in the offline library (fix, see removeAudioTrack).
    void previous;
    syncAudioStateAndCollections();
    await commit("lockIn");
    return { playlist: p };
  };
  H.deleteAudioPlaylist = async (playlistId) => {
    const p = ensureAudioPlaylistExists(playlistId);
    if (p.system) throw new Error("The built-in playlists cannot be deleted.");
    data.lockIn.audio.playlists = data.lockIn.audio.playlists.filter((x) => x.id !== playlistId);
    if (p.imageAssetPath) await removeAsset(p.imageAssetPath);
    syncAudioStateAndCollections();
    await commit("lockIn");
    return {};
  };
  H.moveAudioPlaylist = async (playlistId, direction) => {
    const p = ensureAudioPlaylistExists(playlistId);
    if (p.system) throw new Error("The built-in playlists stay pinned at the top.");
    const all = data.lockIn.audio.playlists;
    const firstCustom = all.findIndex((x) => !x.system);
    const i = all.findIndex((x) => x.id === playlistId);
    const j = direction === "up" ? i - 1 : i + 1;
    if (i < 0 || j < firstCustom || j >= all.length) return {};
    const [moved] = all.splice(i, 1);
    all.splice(j, 0, moved);
    syncAudioStateAndCollections();
    await commit("lockIn");
    return {};
  };
  H.reorderAudioPlaylists = async (orderedIds) => {
    if (!Array.isArray(orderedIds)) return {};
    const all = data.lockIn.audio.playlists;
    const system = all.filter((p) => p.system);
    const custom = all.filter((p) => !p.system);
    const out = [];
    const seen = new Set();
    for (const id of orderedIds) {
      const p = custom.find((x) => x.id === id);
      if (p && !seen.has(id)) {
        out.push(p);
        seen.add(id);
      }
    }
    for (const p of custom) if (!seen.has(p.id)) out.push(p);
    data.lockIn.audio.playlists = [...system, ...out];
    syncAudioStateAndCollections();
    await commit("lockIn");
    return {};
  };

  async function chooseSingleSound(title, relFor, current) {
    const [src] = await chooseAudio(title, false);
    if (!src) return null;
    const fileName = basename(src);
    const rel = relFor(fileName);
    await invoke("lk_import_file", { src, rel });
    bump(rel);
    if (current.assetPath && current.assetPath !== rel) await removeAsset(current.assetPath);
    return { ...current, fileName, assetPath: rel, fileUrl: "", volume: Math.max(0, Math.min(1, Number(current.volume ?? 0.82))) };
  }
  H.chooseTimerBellAudio = async () => {
    const next = await chooseSingleSound("Choose timer bell sound", timerBellAssetPath, data.lockIn.bell || {});
    if (!next) return {};
    data.lockIn.bell = next;
    await commit("lockIn");
    return {};
  };
  H.updateTimerBell = async (updates = {}) => {
    const bell = data.lockIn.bell || { fileName: "", assetPath: "", fileUrl: "", volume: 0.82 };
    if (has(updates, "volume")) bell.volume = Math.max(0, Math.min(1, Number(updates.volume) || 0));
    if (updates.clear && bell.assetPath) {
      await removeAsset(bell.assetPath);
      Object.assign(bell, { fileName: "", assetPath: "", fileUrl: "" });
    }
    data.lockIn.bell = bell;
    await commit("lockIn");
    return {};
  };
  H.chooseAlertSoundAudio = async () => {
    const next = await chooseSingleSound("Choose alert notification sound", alertSoundAssetPath, data.settings.alertSound || {});
    if (!next) return {};
    data.settings.alertSound = next;
    await commit("settings");
    return {};
  };
  H.updateAlertSound = async (updates = {}) => {
    const a = data.settings.alertSound || { fileName: "", assetPath: "", fileUrl: "", volume: 0.82 };
    if (has(updates, "volume")) a.volume = Math.max(0, Math.min(1, Number(updates.volume) || 0));
    if (updates.clear && a.assetPath) {
      await removeAsset(a.assetPath);
      Object.assign(a, { fileName: "", assetPath: "", fileUrl: "" });
    }
    data.settings.alertSound = a;
    await commit("settings");
    return {};
  };

  // lock-in timer
  H.updateLockInTimer = async (updates = {}) => {
    const timer = data.lockIn.timer;
    const presets = normalizeLockInTimerPresets(data.lockIn.presets);
    data.lockIn.presets = presets;
    if (has(updates, "selectedPresetId")) {
      const id = String(updates.selectedPresetId || "").trim();
      if (presets.some((p) => p.id === id)) data.lockIn.selectedPresetId = id;
    }
    if (updates && updates.createPresetFromCurrent) {
      const secs = Math.max(1, Math.ceil(Number(updates.presetDurationSeconds) || Number(timer.durationSeconds) || 1));
      const existing = presets.find((p) => lockInPresetDurationSeconds(p) === secs);
      if (existing) data.lockIn.selectedPresetId = existing.id;
      else {
        const created = { id: createId("lockin-preset"), label: formatLockInPresetLabel(secs), durationSeconds: secs };
        data.lockIn.presets = [...presets, created].sort((a, b) => lockInPresetDurationSeconds(a) - lockInPresetDurationSeconds(b));
        data.lockIn.selectedPresetId = created.id;
      }
    }
    if (has(updates, "removePresetId")) {
      const rid = String(updates.removePresetId || "").trim();
      if (rid && data.lockIn.presets.length > 1) {
        const rest = data.lockIn.presets.filter((p) => p.id !== rid);
        if (rest.length) {
          data.lockIn.presets = rest;
          if (data.lockIn.selectedPresetId === rid) {
            const match = rest.find((p) => lockInPresetDurationSeconds(p) === Math.max(1, Math.ceil(Number(timer.durationSeconds) || 1)));
            data.lockIn.selectedPresetId = (match || rest[0]).id;
          }
        }
      }
    }
    if (has(updates, "durationSeconds")) {
      const ds = Math.max(1, Math.ceil(Number(updates.durationSeconds) || timer.durationSeconds));
      Object.assign(timer, { durationSeconds: ds, remainingSeconds: ds, startedAt: null, endsAt: null, isRunning: false, completedAt: null });
    }
    await commit("lockIn");
    return {};
  };
  H.startLockInTimer = async () => {
    refreshLockInTimerState();
    const timer = data.lockIn.timer;
    const remaining = Math.max(1, Math.ceil(Number(timer.remainingSeconds) || timer.durationSeconds || 60));
    const now = new Date();
    Object.assign(timer, { isRunning: true, startedAt: now.toISOString(), endsAt: new Date(now.getTime() + remaining * 1000).toISOString(), remainingSeconds: remaining, completedAt: null });
    await commit("lockIn");
    return {};
  };
  H.pauseLockInTimer = async () => {
    refreshLockInTimerState();
    const timer = data.lockIn.timer;
    const rem = Number(timer.remainingSeconds);
    Object.assign(timer, { isRunning: false, startedAt: null, endsAt: null, remainingSeconds: Math.max(0, Math.ceil(Number.isFinite(rem) ? rem : Number(timer.durationSeconds) || 0)) });
    await commit("lockIn");
    return {};
  };
  H.resetLockInTimer = async () => {
    const timer = data.lockIn.timer;
    Object.assign(timer, { isRunning: false, startedAt: null, endsAt: null, completedAt: null, remainingSeconds: Math.max(1, Math.ceil(Number(timer.durationSeconds) || 3000)) });
    await commit("lockIn");
    return {};
  };

  // Feature layers (song-media.js) read a track's cover / video without a round trip.
  (window.LK = window.LK || {}).track = (id) => {
    const t = data && data.lockIn.audio.tracks.find((x) => x.id === id);
    if (!t) return null;
    return {
      id: t.id, name: t.name, sourceType: t.sourceType, videoId: t.videoId, thumbnailUrl: t.thumbnailUrl,
      thumbUrl: t.thumbAssetPath ? assetUrl(t.thumbAssetPath) : "",
      videoUrl: t.videoAssetPath ? mediaUrl(t.videoAssetPath) : "",
      fileUrl: playUrl(t), videoHasAudio: !!(t.videoHasAudio && t.videoAssetPath),
    };
  };

  // Feature layers (visualizer ring images): pick / read / save an image.
  Object.assign(window.LK, {
    pickImage: async (title) => firstPath(await dialogOpen({ title: title || "Choose an image", multiple: false, directory: false, filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp"] }] })),
    readImage: (src) => invoke("lk_read_image", { src }),            // → data URL
    saveDataUrl: async (rel, dataUrl) => { await invoke("lk_write_data_url", { rel, dataUrl }); bump(rel); return assetUrl(rel); },
    assetUrl: (rel) => assetUrl(rel),
    removeAsset: (rel) => removeAsset(rel),
    onFileDrop: (fn) => { dropSubs.add(fn); return () => dropSubs.delete(fn); }, // fn(paths, cssPos) → true if handled
  });

  // ───────────────────────── window.lockin ─────────────────────────
  const api = {};
  for (const [name, fn] of Object.entries(H)) {
    api[name] = async (...args) => {
      try {
        await ready;
        const extra = (await fn(...args)) || {};
        if (name !== "getState") broadcastState();
        return { ok: true, state: publicState(), ...extra };
      } catch (error) {
        console.error(`[lockin] ${name}:`, error);
        return { ok: false, error: cleanError(error), state: data ? publicState() : undefined };
      }
    };
  }
  const subscribe = (kind) => (callback) => {
    subs[kind].add(callback);
    if (queued[kind] && queued[kind].length) {
      const items = queued[kind].splice(0);
      setTimeout(() => items.forEach((p) => dispatch(kind, p)), 0);
    }
    return () => subs[kind].delete(callback);
  };
  api.onStateUpdated = subscribe("state");
  api.onAlert = subscribe("alert");
  api.onNavigate = subscribe("navigate");
  api.onWindowVisibility = subscribe("visibility");
  api.onYtdlpUpdateLine = (cb) => { let un = null; let dead = false; listen("lk-ytdlp-update", (e) => cb(e.payload)).then((u) => { if (dead) u(); else un = u; }); return () => { dead = true; if (un) un(); }; };
  api.onYoutubeDownloadProgress = (cb) => { let un = null; let dead = false; listen("lk-ytdl", (e) => cb(e.payload)).then((u) => { if (dead) u(); else un = u; }); return () => { dead = true; if (un) un(); }; };
  window.lockin = api;

  // ───────────────────────── window behaviour ─────────────────────────
  // Live wallpaper + visibility: pause video when the window is hidden.
  const wallpaperVideos = () => document.querySelectorAll("video.app-wallpaper-video, video.lk-autoplay");
  function tryPlay(v) {
    // Wallpaper sound (native-audio.js) unmutes the video on purpose: leave it.
    if (!v.dataset.lkSound) {
      v.muted = true;
      v.defaultMuted = true;
      v.setAttribute("muted", "");
    }
    v.setAttribute("playsinline", "");
    if (v.dataset.lkCovered || v.dataset.lkHeld) return; // hidden under / paused with a song video
    if (document.visibilityState === "hidden" || !v.paused) return;
    v.play().catch(() => {});
  }
  const playAll = () => wallpaperVideos().forEach(tryPlay);
  // New wallpaper <video> elements (React mounts one per file) get the same treatment.
  LK.dom.onAdded((n) => {
    if (n instanceof HTMLVideoElement && (n.classList.contains("app-wallpaper-video") || n.classList.contains("lk-autoplay"))) {
      for (const ev of ["loadeddata", "canplay"]) n.addEventListener(ev, () => tryPlay(n));
      tryPlay(n);
    }
  });
  for (const ev of ["focus", "pointerdown", "keydown", "pageshow"]) window.addEventListener(ev, playAll, true);
  document.addEventListener("visibilitychange", () => {
    const visible = document.visibilityState !== "hidden";
    if (visible) playAll();
    else wallpaperVideos().forEach((v) => v.pause());
    dispatch("visibility", { visible });
  });

  // Drag the window by the sidebar / top bar (Electron used -webkit-app-region).
  const NO_DRAG = "button, a, input, select, textarea, label, [role=button], [contenteditable], .sidebar-playlists, .goal-menu, .app-mode-toggle, .tracking-pill";
  window.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || e.detail > 1) return;
    const t = e.target instanceof Element ? e.target : null;
    if (!t || t.closest(NO_DRAG)) return;
    const inSidebar = t.closest(".sidebar");
    const inTop = t.closest(".topbar") && !t.closest(".topbar *:not(div):not(span):not(h1):not(h2):not(p)");
    if (inSidebar || inTop || e.clientY < 28) invoke("plugin:window|start_dragging", { label: "main" }).catch(() => {});
  });
  window.addEventListener("dblclick", (e) => {
    const t = e.target instanceof Element ? e.target : null;
    if (t && !t.closest(NO_DRAG) && (t.closest(".topbar") || e.clientY < 28)) invoke("lk_window_action", { action: "toggle-maximize" }).catch(() => {});
  });
  // ───────────────────────── wallpaper drag and drop ─────────────────────────
  // Tauri delivers file drops as native events with real paths, so a dropped
  // video is copied by Rust (never read into the page).
  const isMediaPath = (p) => { const ext = String(p || "").split(".").pop().toLowerCase(); return IMAGE_EXTS.includes(ext) || VIDEO_EXTS.includes(ext); };
  // Rust sends window points; with GUI scale (page zoom) CSS px = points / zoom.
  const cssPos = (pos) => { const z = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--lk-gui-zoom")) || 1; return pos ? { x: pos.x / z, y: pos.y / z } : null; };
  const dropSubs = new Set();
  const dropZoneAt = (pos) => {
    pos = cssPos(pos);
    if (!pos) return null;
    const el = document.elementFromPoint(pos.x, pos.y);
    return el ? el.closest(".wallpaper-dropzone") : null;
  };
  const allZones = () => document.querySelectorAll(".wallpaper-dropzone");
  const clearDrag = () => {
    document.documentElement.classList.remove("lk-dragging-media");
    allZones().forEach((z) => z.classList.remove("is-over"));
  };
  function zoneStatus(zone, text, kind, ms) {
    zone.dataset.status = text;
    zone.dataset.statusKind = kind || "";
    clearTimeout(zone._lkStatusTimer);
    if (ms) zone._lkStatusTimer = setTimeout(() => { delete zone.dataset.status; delete zone.dataset.statusKind; }, ms);
  }
  let dragHasMedia = false;
  async function onDrop(p) {
    for (const fn of dropSubs) { try { if (fn(p.paths || [], cssPos(p.position))) { clearDrag(); return; } } catch (e) {} }
    const zone = dropZoneAt(p.position);
    clearDrag();
    if (!zone) return;
    const file = (p.paths || []).find(isMediaPath);
    if (!file) { zoneStatus(zone, "That file isn't an image or video", "error", 2600); return; }
    zone.classList.add("is-busy");
    zoneStatus(zone, "Setting wallpaper…", "busy");
    const r = await api.setWallpaperFromPath(zone.dataset.mode || "", file);
    zone.classList.remove("is-busy");
    zoneStatus(zone, r && r.ok ? "Wallpaper updated" : (r && r.error) || "Could not use that file", r && r.ok ? "ok" : "error", 2200);
  }
  listen("lk-drag", (e) => {
    const p = e.payload || {};
    if (p.type === "enter") {
      dragHasMedia = (p.paths || []).some(isMediaPath);
      if (dragHasMedia) document.documentElement.classList.add("lk-dragging-media");
    } else if (p.type === "over") {
      if (!dragHasMedia) return;
      const over = dropZoneAt(p.position);
      allZones().forEach((z) => z.classList.toggle("is-over", z === over));
    } else if (p.type === "drop") {
      onDrop(p);
    } else {
      clearDrag();
    }
  }).catch(() => {});

  // ───────────────────────── wallpaper video ─────────────────────────
  // While the video plays, WebKit shows it directly (hardware decoded, no JS
  // per frame). macOS Low Power Mode makes WebKit refuse to start it
  // (NotAllowedError) and draw its own play button; then the video is hidden
  // and the same file plays inside an <img> (WebKit animates MP4/MOV there like
  // a GIF), until playback is allowed again. The video pauses while the window
  // is hidden.
  function mirrorToCanvas(video) {
    if (video._lkWall) return;
    video._lkWall = true;
    const wrap = document.createElement("div");
    wrap.className = "app-wallpaper app-wallpaper-canvaswrap";
    wrap.setAttribute("aria-hidden", "true");
    video.after(wrap);
    let fallback = null;
    const useFallback = (on) => {
      if (on && !fallback && window.__lkPower === "saver") return; // no software-decoded video in battery saver
      if (on && !fallback) {
        fallback = document.createElement("img");
        fallback.className = "app-wallpaper-imgvideo";
        fallback.alt = "";
        fallback.decoding = "async";
        fallback.crossOrigin = "anonymous";
        fallback.src = video.currentSrc || video.src;
        wrap.appendChild(fallback);
      }
      wrap.classList.toggle("is-img-fallback", !!on);
      video.classList.toggle("lk-video-source", !!on);
      if (!on && fallback) { fallback.remove(); fallback = null; }
    };
    const tryStart = () => {
      if (window.__lkPower === "saver") return;
      if (document.visibilityState === "hidden" || !video.paused || !video.isConnected) return;
      const p = video.play();
      if (p && p.catch) p.then(() => useFallback(false)).catch((e) => { if (e && e.name === "NotAllowedError") useFallback(true); });
    };
    // WebKit lifts the Low Power Mode block for play() called inside a user gesture:
    // the first click or key press swaps the heavy <img> fallback for the hardware-decoded video.
    const onGesture = () => {
      if (!video.isConnected) return dropGesture();
      if (window.__lkPower === "saver") return;
      if (!fallback && !video.paused) return dropGesture();
      const p = video.play();
      if (p && p.then) p.then(() => { useFallback(false); dropGesture(); }).catch(() => {});
    };
    const dropGesture = () => { window.removeEventListener("pointerdown", onGesture, true); window.removeEventListener("keydown", onGesture, true); };
    window.addEventListener("pointerdown", onGesture, true);
    window.addEventListener("keydown", onGesture, true);
    video._lkStart = tryStart;
    // Battery saver: the wallpaper never plays; show one still frame instead.
    video.addEventListener("play", () => { if (window.__lkPower === "saver") video.pause(); });
    video.addEventListener("loadeddata", () => { if (window.__lkPower === "saver" && window.__lkWallSync) window.__lkWallSync(); });
    if (window.__lkPower === "saver" && window.__lkWallSync) requestAnimationFrame(window.__lkWallSync);
    video.addEventListener("playing", () => useFallback(false));
    video.addEventListener("canplay", tryStart);
    video.addEventListener("loadedmetadata", tryStart);
    tryStart(); // a refused play() rejects at once, even before any data loads
    const onVis = () => {
      if (!video.isConnected) return document.removeEventListener("visibilitychange", onVis);
      if (document.visibilityState === "hidden") { if (!video.paused) video.pause(); }
      else tryStart();
    };
    document.addEventListener("visibilitychange", onVis);
    // React replaces the <video> when the wallpaper changes: drop our layer with it.
    new MutationObserver((_, mo) => { if (!video.isConnected) { wrap.remove(); mo.disconnect(); document.removeEventListener("visibilitychange", onVis); } })
      .observe(video.parentNode || document.body, { childList: true });
  }
  const mirrorAll = () => document.querySelectorAll("video.app-wallpaper-video").forEach(mirrorToCanvas);
  LK.dom.onAdded((n) => {
    if (n instanceof HTMLVideoElement && n.classList.contains("app-wallpaper-video")) mirrorToCanvas(n);
    else if (n.querySelector("video.app-wallpaper-video")) mirrorAll();
  });
  mirrorAll();

  // Wallpaper blur under 2 px is invisible but still costs a full-screen filter pass per frame.
  let wallShell = null;
  const syncWallSharp = () => {
    const shell = document.querySelector(".app-shell");
    if (!shell || !shell.isConnected) { wallShell = null; return void setTimeout(syncWallSharp, 400); }
    if (shell !== wallShell) { wallShell = shell; new MutationObserver(syncWallSharp).observe(shell, { attributes: true, attributeFilter: ["style"] }); }
    const px = parseFloat(shell.style.getPropertyValue("--wallpaper-blur") || getComputedStyle(shell).getPropertyValue("--wallpaper-blur"));
    document.documentElement.classList.toggle("lk-wall-sharp", Number.isFinite(px) && px < 2);
  };
  syncWallSharp();

  // ───────────────────────── page shortcuts + nav glide ─────────────────────────
  // ⌘1–7 jumps to Pulse, Tools, Tasks, Calendar, Locks, Settings, About.
  window.addEventListener("keydown", (e) => {
    if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey) return;
    const n = Number(e.key);
    if (!(n >= 1 && n <= 9)) return;
    const btn = document.querySelectorAll(".nav-stack button")[n - 1];
    if (!btn) return;
    e.preventDefault();
    btn.click();
  });
  // Studio skin: one highlight that slides to the active nav pill.
  if (LK_UI === "studio") {
    let glide = null, navEl = null, mo = null;
    const place = () => {
      if (!navEl || !navEl.isConnected) return;
      const act = navEl.querySelector("button.active");
      if (!act) { glide.style.opacity = "0"; return; }
      glide.style.opacity = "1";
      // Measure on screen and divide by the nav's own scale: offsetLeft/Width
      // disagree with transforms under CSS zoom (Top bar size) in WebKit.
      const nr = navEl.getBoundingClientRect(), ar = act.getBoundingClientRect();
      const z = navEl.offsetWidth ? nr.width / navEl.offsetWidth : 1;
      const bl = navEl.clientLeft || 0, bt = navEl.clientTop || 0;
      glide.style.width = ar.width / z + "px";
      glide.style.height = ar.height / z + "px";
      glide.style.transform = `translate(${(ar.left - nr.left) / z - bl}px, ${(ar.top - nr.top) / z - bt}px)`;
    };
    // labels show/hide and buttons resize after a page switch: measure again once things settle
    let settleT = 0;
    const placeSettled = () => { requestAnimationFrame(place); clearTimeout(settleT); settleT = setTimeout(() => { place(); setTimeout(place, 260); }, 120); };
    const attach = () => {
      const nav = document.querySelector(".nav-stack");
      if (!nav || nav === navEl) return;
      navEl = nav;
      glide = document.createElement("span");
      glide.className = "lk-nav-glide";
      glide.setAttribute("aria-hidden", "true");
      nav.insertBefore(glide, nav.firstChild);
      nav.classList.add("lk-has-glide");
      if (mo) mo.disconnect();
      mo = new MutationObserver(placeSettled);
      mo.observe(nav, { attributes: true, childList: true, subtree: true, attributeFilter: ["class"] });
      nav.addEventListener("transitionend", (e) => { if (e.target !== glide) place(); });
      new ResizeObserver(() => place()).observe(nav);
      requestAnimationFrame(() => { glide.style.transition = "none"; place(); requestAnimationFrame(() => { glide.style.transition = ""; }); });
    };
    LK.dom.onChange(attach);
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => place());
    window.addEventListener("resize", () => place());
    window.addEventListener("lockin-glass", placeSettled);
  }

  // ───────────────────────── text rise (css/text-motion.css) ─────────────────────────
  // When a page, menu or dialog opens, its visible text fades up from below
  // with a short blur. Runs once per open: tag the text with .lk-tx and an
  // index for the stagger; the CSS spring does the rest, and the tag is removed
  // when it ends, so nothing keeps animating. Off-screen text is left alone.
  const TX_ROOTS = ".workspace-view, .context-menu, .goal-menu, .modal-sheet, .lk-power-menu";
  const TX_SKIP = "input, textarea, select, svg, canvas, video, img, .nav-stack, .lk-tx, [contenteditable]";
  const TX_MAX = 48;
  const txReduced = window.matchMedia ? window.matchMedia("(prefers-reduced-motion: reduce)") : { matches: false };
  const txDone = (e) => {
    const el = e.currentTarget;
    if (e.animationName !== "lk-tx-up") return;
    el.classList.remove("lk-tx");
    el.style.removeProperty("--lk-i");
    el.removeEventListener("animationend", txDone);
    el.removeEventListener("animationcancel", txDone);
  };
  function txRise(root) {
    if (txReduced.matches || !root.isConnected || window.__lkPower === "saver") return;
    const vh = window.innerHeight, vw = window.innerWidth;
    const found = [];
    const walk = (node) => {
      for (const c of node.children) {
        if (found.length >= TX_MAX) return;
        if (c.matches(TX_SKIP)) continue;
        const r = c.getBoundingClientRect();
        if (!r.width || !r.height || r.top > vh || r.left > vw) continue; // hidden or below the screen
        if (r.bottom < 0 || r.right < 0) continue;
        let own = false;
        for (const t of c.childNodes) if (t.nodeType === 3 && t.data.trim()) { own = true; break; }
        if (own) found.push(c); else walk(c);
      }
    };
    walk(root);
    let i = 0;
    for (const el of found) {
      el.style.setProperty("--lk-i", String(Math.min(i++, 16)));
      el.addEventListener("animationend", txDone);
      el.addEventListener("animationcancel", txDone);
      el.classList.add("lk-tx");
    }
  }
  LK.dom.onAdded((n) => {
    const roots = n.matches(TX_ROOTS) ? [n] : n.querySelectorAll(TX_ROOTS);
    for (const r of roots) { if (r.matches(".workspace-view")) requestAnimationFrame(() => txRise(r)); else txRise(r); } // menus: tag before first paint, no flash
  });
  // A menu that is already open is reused by React when you right-click
  // again (it only moves), so no new node appears: replay it by hand.
  // Hide the open menu the moment the right button goes down, then replay it in
  // the same task React moves it (a MutationObserver runs before the browser
  // paints), so the old menu never shows one full-opacity frame at the new spot.
  const txHidden = new Set();
  const txUnhide = (m) => { m.style.removeProperty("opacity"); txHidden.delete(m); };
  const txMoveObs = new MutationObserver((recs) => {
    const seen = new Set();
    for (const r of recs) { const m = r.target; if (seen.has(m) || !txHidden.has(m)) continue; seen.add(m); txUnhide(m); txReplay(m); }
    if (!txHidden.size) txMoveObs.disconnect();
  });
  const txFlush = () => { for (const m of [...txHidden]) { txUnhide(m); if (m.isConnected) txReplay(m); } txMoveObs.disconnect(); };
  const txNoteMenus = (e) => {
    if (e.button !== 2 && e.type !== "contextmenu") return;
    const open = document.querySelectorAll(".context-menu:not(.lk-day-menu)");
    if (!open.length) return;
    for (const m of open) {
      if (txHidden.has(m)) continue;
      txHidden.add(m);
      m.style.setProperty("opacity", "0", "important");
      txMoveObs.observe(m, { attributes: true, attributeFilter: ["style", "class"] });
    }
    // Right-click on the same spot (no move) or a menu that closes: show again,
    // right after React has handled the contextmenu event (or soon after a stray press).
    setTimeout(txFlush, e.type === "contextmenu" ? 0 : 250);
  };
  window.addEventListener("pointerdown", txNoteMenus, true);
  window.addEventListener("contextmenu", txNoteMenus, true);
  function txReplay(root) {
    for (const el of root.querySelectorAll(".lk-tx")) { el.classList.remove("lk-tx"); el.style.removeProperty("--lk-i"); }
    root.style.setProperty("animation", "none", "important");
    void root.offsetWidth; // restart the container animation too
    root.style.removeProperty("animation");
    txRise(root);
  }
  window.lockinTextReplay = txReplay;
  // the first page is already on screen when the bridge starts
  const txFirst = () => { const v = document.querySelector(".workspace-view"); if (v) txRise(v); else setTimeout(txFirst, 120); };
  requestAnimationFrame(txFirst);
  window.lockinTextRise = txRise; // devtools: lockinTextRise(document.querySelector('.workspace-view'))

  // ───────────────────────── calendar: right-click a day ─────────────────────────
  // Same look as the goal menu (.context-menu). Acts on the active goal's tasks
  // for that date. "Copy tasks" also keeps them for "Paste tasks" on another day.
  let dayMenu = null, dayClip = [];
  const DAY_ICONS = {
    add: '<path d="M5 12h14"/><path d="M12 5v14"/>',
    open: '<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>',
    copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
    paste: '<rect width="8" height="4" x="8" y="2" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>',
    today: '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
    tomorrow: '<path d="m9 18 6-6-6-6"/>',
    done: '<path d="M20 6 9 17l-5-5"/>',
    clear: '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>',
  };
  const dayIcon = (k) => `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${DAY_ICONS[k]}</svg>`;
  function closeDayMenu() {
    if (!dayMenu) return;
    dayMenu.remove();
    dayMenu = null;
    document.removeEventListener("pointerdown", dayOutside, true);
    document.removeEventListener("keydown", dayEsc, true);
  }
  const dayOutside = (e) => { if (dayMenu && !dayMenu.contains(e.target) && !(e.button === 2 && e.target.closest && e.target.closest(".calendar-day"))) closeDayMenu(); };
  const dayEsc = (e) => { if (e.key === "Escape") { e.stopPropagation(); closeDayMenu(); } };
  function dayTasks(date) { return data ? data.tasks.filter((t) => t.goalId === data.activeGoalId && t.dueDate === date) : []; }
  function shiftDate(key, days) { const [y, m, d] = key.split("-").map(Number); return localDateKey(new Date(y, m - 1, d + days)); }
  function openDayMenu(cell, x, y) {
    closeDayMenu();
    const date = cell.dataset.date;
    const tasks = dayTasks(date);
    const open = tasks.filter((t) => t.status !== "done");
    const today = localDateKey();
    const [yy, mm, dd] = date.split("-").map(Number);
    const label = new Date(yy, mm - 1, dd).toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" });
    const items = [
      { k: "add", t: "Add task" },
      { k: "open", t: "Open day" },
      { k: "copy", t: tasks.length ? `Copy tasks (${tasks.length})` : "Copy tasks", off: !tasks.length },
      { k: "paste", t: dayClip.length ? `Paste tasks (${dayClip.length})` : "Paste tasks", off: !dayClip.length },
      { k: "today", t: "Move open to today", off: !open.length || date === today },
      { k: "tomorrow", t: "Move open to next day", off: !open.length },
      { k: "done", t: "Mark all done", off: !open.length },
      { k: "clear", t: "Clear day", off: !tasks.length, danger: true },
    ];
    const m = document.createElement("div");
    m.className = "context-menu project-context-menu lk-day-menu";
    m.innerHTML = `<div class="lk-day-menu-title">${label}</div>` + items.map((i) =>
      `<button type="button" data-k="${i.k}"${i.off ? " disabled" : ""}${i.danger ? ' class="danger"' : ""}>${dayIcon(i.k)}${i.t}</button>`).join("");
    (document.querySelector(".app-shell") || document.body).appendChild(m);
    const r = m.getBoundingClientRect();
    m.style.left = Math.round(Math.min(x, window.innerWidth - r.width - 8)) + "px";
    m.style.top = Math.round(Math.min(y, window.innerHeight - r.height - 8)) + "px";
    let armed = false;
    m.addEventListener("click", async (e) => {
      const b = e.target.closest("button[data-k]");
      if (!b || b.disabled) return;
      const k = b.dataset.k;
      const api = window.lockin;
      if (k === "add") { closeDayMenu(); cell.click(); requestAnimationFrame(() => { const add = document.querySelector(".day-panel .primary-action"); if (add) add.click(); }); return; }
      if (k === "open") { closeDayMenu(); cell.click(); return; }
      if (k === "copy") {
        dayClip = tasks.map((t) => ({ title: t.title, notes: t.notes, priority: t.priority }));
        const text = tasks.map((t) => `${t.status === "done" ? "✓" : "•"} ${t.title}`).join("\n");
        try { await navigator.clipboard.writeText(text); } catch (err) { /* in-app copy still works */ }
        b.lastChild.textContent = `Copied ${tasks.length}`;
        setTimeout(closeDayMenu, 450);
        return;
      }
      if (k === "clear" && !armed) { armed = true; b.lastChild.textContent = `Click again to delete ${tasks.length}`; b.classList.add("armed"); return; }
      closeDayMenu();
      if (k === "paste") for (const t of dayClip) await api.createTask({ ...t, dueDate: date, goalId: data.activeGoalId });
      else if (k === "today") for (const t of open) await api.updateTask(t.id, { dueDate: today });
      else if (k === "tomorrow") for (const t of open) await api.updateTask(t.id, { dueDate: shiftDate(date, 1) });
      else if (k === "done") for (const t of open) await api.updateTask(t.id, { status: "done" });
      else if (k === "clear") for (const t of tasks) await api.deleteTask(t.id);
    });
    dayMenu = m;
    document.addEventListener("pointerdown", dayOutside, true);
    document.addEventListener("keydown", dayEsc, true);
  }
  document.addEventListener("contextmenu", (e) => {
    const cell = e.target.closest && e.target.closest(".calendar-day[data-date]");
    if (!cell) return;
    e.preventDefault();
    openDayMenu(cell, e.clientX, e.clientY);
  });
  window.addEventListener("scroll", closeDayMenu, true);

  // ───────────────────────── scroll motion blur ─────────────────────────
  // Settings › Appearance › Motion blur. While the page scrolls, the top-level
  // panels get a small blur that follows the scroll speed and fades out when it
  // stops. Only panels are blurred (never a parent of a glass panel), so the
  // frosted glass keeps working, and nothing runs when the page is still.
  const MB_MAX = { low: 2.5, medium: 4.5, high: 7 };
  let mb = { el: null, targets: [], cur: 0, vel: 0, lastY: 0, lastT: 0, raf: 0, idleT: 0 };
  function mbSettings() {
    if (window.__lkPower && window.__lkPower !== "full") return null; // Balanced and Saver: no scroll blur
    if (!data || data.settings.lowMemoryMode) return null;
    const a = (data.settings.appearanceModes || {})[activeAppearanceModeKey(data)] || {};
    if (!a.motionBlurEnabled) return null;
    const amount = Math.max(0, Math.min(100, Number(a.motionBlur ?? 50))) / 100;
    if (!amount) return null;
    return { amount, max: MB_MAX[a.motionBlurQuality] || MB_MAX.medium };
  }
  function mbTargets(scroller) {
    const out = [];
    const view = scroller.querySelector(".workspace-view") || scroller;
    const walk = (node) => {
      for (const c of node.children) {
        if (!c.offsetWidth && !c.offsetHeight) continue; // hidden page or element
        const cs = getComputedStyle(c);
        const glass = cs.backdropFilter !== "none" || cs.webkitBackdropFilter && cs.webkitBackdropFilter !== "none";
        if (glass || (!c.children.length && c.offsetHeight)) out.push(c);
        else walk(c);
      }
    };
    walk(view);
    // only what is on screen (plus a screen of margin) gets the filter
    const vh = window.innerHeight;
    return out.filter((el) => { const r = el.getBoundingClientRect(); return r.bottom > -vh && r.top < vh * 2 && r.width > 0; });
  }
  function mbStop() {
    cancelAnimationFrame(mb.raf);
    mb.raf = 0;
    mb.targets.forEach((t) => t.classList.remove("lk-mb"));
    if (mb.el) mb.el.style.removeProperty("--lk-mb");
    mb.targets = [];
    mb.cur = 0;
    mb.vel = 0;
  }
  function mbFrame(now) {
    const cfg = mbSettings();
    if (!cfg || !mb.el) return mbStop();
    if (now - mb.lastT > 60) mb.vel *= 0.6; // no scroll event lately: settle
    const target = Math.min(cfg.max, Math.abs(mb.vel) * 1.6 * cfg.amount);
    mb.cur += (target - mb.cur) * (target > mb.cur ? 0.5 : 0.22);
    // stop only once scrolling has been still for a moment (the first
    // frames after a scroll starts have no speed measured yet)
    if (mb.cur < 0.15 && target < 0.15 && performance.now() - mb.lastT > 180) return mbStop();
    mb.el.style.setProperty("--lk-mb", mb.cur.toFixed(2) + "px");
    mb.raf = requestAnimationFrame(mbFrame);
  }
  document.addEventListener("scroll", (e) => {
    const el = e.target;
    if (!(el instanceof Element) || !el.matches("main.workspace")) return;
    if (!mbSettings()) return;
    const now = performance.now();
    const y = el.scrollTop;
    if (mb.el !== el || !mb.raf) {
      mbStop();
      mb.el = el;
      mb.lastY = y;
      mb.lastT = now;
      mb.targets = mbTargets(el);
      mb.targets.forEach((t) => t.classList.add("lk-mb"));
      mb.raf = requestAnimationFrame(mbFrame);
      return;
    }
    const dt = Math.max(1, now - mb.lastT);
    mb.vel = mb.vel * 0.5 + ((y - mb.lastY) / dt) * 0.5; // px per ms
    mb.lastY = y;
    mb.lastT = now;
  }, { capture: true, passive: true });

  // ───────────────────────── lock-in block screen ─────────────────────────
  // Like Lockin Lite: when Lock-in mode catches an unproductive app, the window
  // goes full screen above every app (Rust: lk_block_fullscreen) and turns into
  // a red "LOCK IN." screen until the user says they're back.
  let blockEl = null;
  const esc = (t) => String(t || "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  function showBlockScreen(payload) {
    const p = payload || {};
    const app = String(p.appName || "").trim();
    const reason = app ? `You switched to <b>${esc(app)}</b>, an unproductive app. Stay focused.` : esc(p.body || "You switched to an unproductive app. Stay focused.");
    if (!blockEl) {
      blockEl = document.createElement("div");
      blockEl.className = "lk-block";
      blockEl.setAttribute("role", "alertdialog");
      blockEl.setAttribute("aria-modal", "true");
      blockEl.innerHTML = `
        <div class="lk-block-inner">
          <div class="lk-block-icon" aria-hidden="true">
            <svg width="56" height="56" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="M12 8v4"/><path d="M12 16h.01"/></svg>
          </div>
          <h1 class="lk-block-title">LOCK IN.</h1>
          <p class="lk-block-reason"></p>
          <div class="lk-block-actions">
            <button type="button" class="lk-block-back">OK, I'm back.</button>
            <button type="button" class="lk-block-snooze">Give me a minute</button>
          </div>
        </div>`;
      blockEl.querySelector(".lk-block-back").addEventListener("click", () => hideBlockScreen(0));
      blockEl.querySelector(".lk-block-snooze").addEventListener("click", () => hideBlockScreen(60));
      document.body.appendChild(blockEl);
    }
    blockEl.querySelector(".lk-block-reason").innerHTML = reason;
    blockEl.classList.remove("hide");
    blockEl.classList.add("show");
    invoke("lk_block_fullscreen", { on: true }).catch(() => {});
    watchBlockExit(true);
    setTimeout(() => blockEl && blockEl.querySelector(".lk-block-back").focus(), 50);
  }
  function hideBlockScreen(snoozeSeconds) {
    if (!blockEl || !blockEl.classList.contains("show")) return;
    blockEl.classList.remove("show");
    blockEl.classList.add("hide");
    watchBlockExit(false);
    invoke("lk_block_fullscreen", { on: false }).catch(() => {});
    if (snoozeSeconds) invoke("lk_snooze_block", { seconds: snoozeSeconds }).catch(() => {});
    // Stop the alert sound through the app's own toast button.
    document.querySelectorAll(".toast.error .toast-action").forEach((b) => b.click());
  }
  // Leaving Lock-in mode clears the block screen. The check only runs while
  // the block screen is up, so an idle app has no 1 s wake-up.
  let blockWatch = 0;
  function watchBlockExit(on) {
    clearInterval(blockWatch);
    blockWatch = on ? setInterval(() => { if (blockEl && data && !data.lockinMode) hideBlockScreen(0); }, 1000) : 0;
  }
  window.lockinBlockScreen = { show: showBlockScreen, hide: hideBlockScreen };


  // ── page log (writes to ~/Library/Logs/com.epicn.lockin/page.log) ──
  const lkLog = (...a) => invoke("lk_log", { line: a.map((x) => (typeof x === "string" ? x : JSON.stringify(x))).join(" ") }).catch(() => {});
  window.lkLog = lkLog;
  window.addEventListener("error", (e) => lkLog("error", e.message, e.filename, e.lineno));
  window.addEventListener("unhandledrejection", (e) => lkLog("rejection", String(e.reason)));
  // ───────────────────────── focus view (F) ─────────────────────────
  // F hides every panel: only the live wallpaper and the music visualiser stay.
  // The visualiser is switched to its fullscreen placement while focus view is
  // on, and the user's own visualiser settings are put back on exit.
  const VIZ_KEY = "lockin-viz";
  const VIZ_BACKUP = "lockin-viz-prefocus";
  const vizChanged = () => window.dispatchEvent(new Event("viz-settings-changed"));
  function restoreViz() {
    const saved = localStorage.getItem(VIZ_BACKUP);
    if (saved === null) return false;
    if (saved === "__none__") localStorage.removeItem(VIZ_KEY);
    else localStorage.setItem(VIZ_KEY, saved);
    localStorage.removeItem(VIZ_BACKUP);
    return true;
  }
  restoreViz(); // the app was closed while focus view was on
  let focusHintEl = null;
  let idleTimer = 0;
  function showFocusHint(text) {
    if (!focusHintEl) {
      focusHintEl = document.createElement("div");
      focusHintEl.className = "lk-focus-hint";
      focusHintEl.setAttribute("role", "status");
      document.body.appendChild(focusHintEl);
    }
    focusHintEl.textContent = text;
    focusHintEl.classList.remove("show");
    void focusHintEl.offsetWidth;
    focusHintEl.classList.add("show");
  }
  const markActive = () => {
    const root = document.documentElement;
    root.classList.remove("lk-focus-idle");
    clearTimeout(idleTimer);
    if (root.classList.contains("lk-focus")) idleTimer = setTimeout(() => root.classList.add("lk-focus-idle"), 2000);
  };
  function setFocusView(on) {
    const root = document.documentElement;
    if (on === root.classList.contains("lk-focus")) return;
    if (on) {
      if (localStorage.getItem(VIZ_BACKUP) === null) localStorage.setItem(VIZ_BACKUP, localStorage.getItem(VIZ_KEY) ?? "__none__");
      let viz = {};
      try { viz = JSON.parse(localStorage.getItem(VIZ_KEY) || "{}") || {}; } catch (_e) { viz = {}; }
      localStorage.setItem(VIZ_KEY, JSON.stringify({ ...viz, vizEnabled: true, vizPlacement: "fullscreen", vizLayering: "above" }));
      vizChanged();
      root.classList.add("lk-focus");
      const hasMusic = !!document.querySelector(".global-transport-bar");
      showFocusHint(hasMusic ? "Focus view · Space to play or pause · F or Esc to exit" : "Focus view · add music to see the waveform · F or Esc to exit");
      markActive();
    } else {
      root.classList.remove("lk-focus", "lk-focus-idle");
      clearTimeout(idleTimer);
      if (restoreViz()) vizChanged();
      if (focusHintEl) focusHintEl.classList.remove("show");
    }
  }
  const isTyping = (t) => t instanceof Element && !!t.closest("input, textarea, select, [contenteditable=''], [contenteditable='true']");
  // Shift+F: the window fills the whole screen it is on (no corners, no
  // close/minimise/zoom buttons; Rust lk_fill_screen). Independent of F.
  async function setFillScreen(on) {
    const root = document.documentElement;
    if (on === root.classList.contains("lk-fill")) return;
    root.classList.toggle("lk-fill", on); // at once, so the UI doesn't wait on Rust
    try {
      const now = await invoke("lk_fill_screen", { on });
      root.classList.toggle("lk-fill", !!now);
    } catch (_e) { root.classList.remove("lk-fill"); }
    if (on && !root.classList.contains("lk-focus")) showFocusHint("Fill screen · Shift+F or Esc to exit");
  }
  window.addEventListener("keydown", (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || e.repeat || isTyping(e.target)) return;
    const root = document.documentElement;
    if (root.classList.contains("lk-trap-editing")) return; // the Trap placement editor owns the keys
    const focusOn = root.classList.contains("lk-focus");
    // e.code, not e.key: Caps Lock must not turn F into Shift+F
    if (e.code === "KeyF" && e.shiftKey) { e.preventDefault(); setFillScreen(!root.classList.contains("lk-fill")); }
    else if (e.code === "KeyF") { e.preventDefault(); setFocusView(!focusOn); }
    else if (e.key === "Escape" && focusOn) { e.preventDefault(); e.stopPropagation(); setFocusView(false); }
    else if (e.key === "Escape" && root.classList.contains("lk-fill") && !document.querySelector(".context-menu, .lk-settings-window, [role=dialog]")) {
      e.preventDefault(); e.stopPropagation(); setFillScreen(false);
    }
  }, true);
  window.lockinFillScreen = setFillScreen;
  window.addEventListener("mousemove", markActive, { passive: true });
  window.addEventListener("pagehide", () => { if (restoreViz()) vizChanged(); });
  window.lockinFocusView = setFocusView;
})();
