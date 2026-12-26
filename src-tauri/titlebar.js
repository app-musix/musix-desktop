// Abinha com minimizar, maximizar e fechar (a janela não tem barra nativa) e ponte MusixDesktop.
// Roda em toda página da janela (tela do endereço e cliente MUSIX do servidor).
(() => {
  if (window.__musixTitlebar) return
  const internals = window.__TAURI_INTERNALS__
  if (!internals || typeof internals.invoke !== 'function') return
  window.__musixTitlebar = true

  const invokeWindow = (cmd, args) => internals.invoke('plugin:window|' + cmd, args)
  const invokeApp = (cmd, args) => internals.invoke(cmd, args || {})

  // ---------- Ponte window.MusixDesktop ----------
  const POLL_MS = 600
  const STALE_MS = 30000
  const uaMatch = (navigator.userAgent || '').match(/MusixDesktop\/([^\s]+)/)
  let _version = uaMatch ? uaMatch[1] : ''
  let _os = ''
  let _updateState = { state: 'idle', current: _version }
  let _lastSig = JSON.stringify(_updateState)
  let _lastFetchAt = 0
  let _inFlight = false
  let _pollTimer = 0
  let _gen = 0

  const isActive = s => !!s && (s.state === 'checking' || s.state === 'downloading')

  const cloneState = s => ({ ...s })

  const clearPoll = () => {
    if (_pollTimer) {
      clearTimeout(_pollTimer)
      _pollTimer = 0
    }
  }

  const applyUpdateState = next => {
    if (!next || typeof next !== 'object') return cloneState(_updateState)
    const normalized = {
      ...next,
      current: next.current || _version,
    }
    if (normalized.current && !_version) {
      _version = normalized.current
    }
    const sig = JSON.stringify(normalized)
    _updateState = normalized
    if (sig !== _lastSig) {
      _lastSig = sig
      window.dispatchEvent(new CustomEvent('musix:update-state', { detail: cloneState(_updateState) }))
    }
    if (isActive(_updateState)) {
      schedulePoll()
    } else {
      clearPoll()
    }
    return cloneState(_updateState)
  }

  const refreshUpdateState = () => {
    if (_inFlight) return Promise.resolve(cloneState(_updateState))
    _inFlight = true
    const reqGen = _gen
    return invokeApp('desktop_get_update_state')
      .then(s => {
        if (reqGen !== _gen) return cloneState(_updateState)
        _lastFetchAt = Date.now()
        return applyUpdateState(s)
      })
      .catch(() => cloneState(_updateState))
      .finally(() => {
        _inFlight = false
      })
  }

  const schedulePoll = () => {
    if (_pollTimer) return
    _pollTimer = setTimeout(() => {
      _pollTimer = 0
      refreshUpdateState().then(s => {
        if (isActive(s)) schedulePoll()
      })
    }, POLL_MS)
  }

  const loadInfo = () =>
    invokeApp('desktop_get_info')
      .then(info => {
        if (info && typeof info === 'object') {
          if (typeof info.version === 'string' && info.version) _version = info.version
          if (typeof info.os === 'string') _os = info.os
          if (!_updateState.current && _version) {
            _updateState = { ..._updateState, current: _version }
            _lastSig = JSON.stringify(_updateState)
          }
        }
        return {
          version: _version,
          os: _os,
          localUrl: '',
          vpnUrl: '',
        }
      })
      .catch(() => ({
        version: _version,
        os: _os,
        localUrl: '',
        vpnUrl: '',
      }))

  window.MusixDesktop = {
    getVersion: () => _version,
    getOs: () => _os,
    getSettings: () => loadInfo(),
    checkUpdate: () =>
      invokeApp('desktop_check_update')
        .then(s => {
          _gen++
          _lastFetchAt = Date.now()
          return applyUpdateState(s)
        })
        .catch(() => refreshUpdateState()),
    installUpdate: () =>
      invokeApp('desktop_install_update')
        .then(s => {
          _gen++
          _lastFetchAt = Date.now()
          return applyUpdateState(s)
        })
        .catch(() => refreshUpdateState()),
    getUpdateState: () => {
      if (!_inFlight && Date.now() - _lastFetchAt > STALE_MS) {
        refreshUpdateState()
      }
      return cloneState(_updateState)
    },
  }

  loadInfo()
  refreshUpdateState()

  // ---------- Abinha de controles da janela ----------
  if (window !== window.top) return

  const ICON = {
    min: '<path d="M1 6h10"/>',
    max: '<rect x="1.5" y="1.5" width="9" height="9" rx="1"/>',
    restore: '<rect x="1.5" y="3.5" width="7" height="7" rx="1"/><path d="M3.5 3.5V2.5a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1"/>',
    close: '<path d="M1.5 1.5l9 9M10.5 1.5l-9 9"/>',
  }
  const svg = d => `<svg viewBox="0 0 12 12" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.2">${d}</svg>`
  const css = `
    #musix-tab{position:fixed;top:0;right:8px;height:26px;padding:0 6px;display:flex;align-items:center;z-index:2147483647;
      background:#111;border:1px solid #222;border-top:0;border-radius:0 0 8px 8px;box-sizing:border-box;user-select:none}
    #musix-tab button{all:unset;box-sizing:border-box;width:28px;height:20px;border-radius:4px;display:grid;place-items:center;
      color:#707070;cursor:default}
    #musix-tab button:hover{background:#222;color:#ececec}
    #musix-tab button.x:hover{background:#fc0404;color:#fff}
    #musix-drag{position:fixed;top:0;left:0;right:120px;height:8px;z-index:2147483646}`
  const mount = () => {
    const style = document.createElement('style')
    style.textContent = css
    const drag = document.createElement('div')
    drag.id = 'musix-drag'
    drag.addEventListener('mousedown', e => {
      if (e.button !== 0) return
      invokeWindow(e.detail === 2 ? 'toggle_maximize' : 'start_dragging', { label: 'main' })
    })
    const tab = document.createElement('div')
    tab.id = 'musix-tab'
    const btn = (cls, d, title, cmd) => {
      const b = document.createElement('button')
      b.className = cls
      b.title = title
      b.innerHTML = svg(d)
      b.addEventListener('click', () => invokeWindow(cmd, { label: 'main' }))
      tab.appendChild(b)
      return b
    }
    btn('', ICON.min, 'Minimizar', 'minimize')
    const maxBtn = btn('', ICON.max, 'Maximizar', 'toggle_maximize')
    btn('x', ICON.close, 'Fechar', 'close')
    const sync = () =>
      invokeWindow('is_maximized', { label: 'main' }).then(m => {
        maxBtn.innerHTML = svg(m ? ICON.restore : ICON.max)
        maxBtn.title = m ? 'Restaurar' : 'Maximizar'
      }).catch(() => {})
    window.addEventListener('resize', sync)
    sync()
    document.documentElement.append(style, drag, tab)
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount)
  else mount()
})()
