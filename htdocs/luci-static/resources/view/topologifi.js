'use strict';
'require view';
'require rpc';

/* Display only: the router sends a finished SVG, this page moves and zooms it.
   It asks for a new one every few seconds while the tab is visible. */

const callRender = rpc.declare({ object: 'topologifi', method: 'render', params: [ 'fold', 'show' ], reject: true });
const callAlias = rpc.declare({ object: 'topologifi', method: 'alias', params: [ 'mac', 'name', 'icon' ], reject: true });

const INTERVAL = 5000;
/* traffic needs two readings: ask for the second one sooner */
const SOON = 2200;
const KEY = 'luci-app-topologifi';
const DEFAULTS = [ 'signal', 'vpn' ];
const KINDS = [ 'computer', 'laptop', 'phone', 'tablet', 'reader', 'screen', 'server', 'camera', 'plug', 'speaker', 'watch', 'console', 'printer', 'router', 'device' ];
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

/* host names come from the network: only ever set as text */
const text = (tag, value, cls) => {
	const el = document.createElement(tag);
	el.textContent = value;
	if (cls)
		el.className = cls;
	return el;
};

return view.extend({
	handleSave: null,
	handleSaveApply: null,
	handleReset: null,

	render() {
		let saved = {};
		try { saved = JSON.parse(localStorage.getItem(KEY)) || {}; } catch (e) {}
		this.show = new Set(saved.show || DEFAULTS);
		this.fold = new Set(saved.fold || []);
		this.infra = !!saved.infra;
		this.pointer = !!saved.pointer;
		this.collapsed = !!saved.collapsed;
		this.x = this.y = 0;
		this.k = 1;
		this.data = null;
		this.seen = new Map();

		this.canvas = E('div', { 'class': 'tp-canvas' });
		this.viewport = E('div', { 'class': 'tp-view' }, [ this.canvas ]);
		this.status = E('span', { 'class': 'tp-status' }, _('Loading…'));
		this.offline = E('em', {});
		this.ports = E('div', {});
		this.events = E('div', { 'class': 'tp-events' });
		this.card = E('div', { 'class': 'tp-card', 'hidden': '' });

		const boxes = new Map();
		const option = (key, label, cls, extra, hint) => {
			boxes.set(key, E('input', { 'type': 'checkbox', 'checked': this.show.has(key) ? '' : null, 'change': (ev) => {
				ev.target.checked ? this.show.add(key) : this.show.delete(key);
				this.store();
				this.change();
			} }));
			return E('label', { 'class': cls || '', 'title': hint || '' }, [ boxes.get(key), E('span', {}, label), extra || '' ]);
		};
		/* on a narrow screen the filters start folded, the picture is what matters */
		const wide = window.innerWidth > 800;
		const group = (title, content, cls) => E('details', { 'open': wide ? '' : null, 'class': cls || '' }, [ E('summary', {}, title), ...content ]);
		const button = (label, title, fn) => E('button', { 'type': 'button', 'class': 'btn cbi-button', 'title': title, 'click': fn }, label);
		/* two buttons of which one is pressed */
		const choice = (labels, current, pick) => {
			const buttons = labels.map(([ label, title ], i) => button(label, title, () => {
				buttons.forEach((b, j) => b.classList.toggle('tp-on', i == j));
				pick(i == 1);
				this.store();
			}));
			buttons[current ? 1 : 0].classList.add('tp-on');
			return E('div', { 'class': 'tp-choice' }, buttons);
		};
		const clear = () => {
			this.show = new Set(DEFAULTS);
			this.fold.clear();
			boxes.forEach((box, key) => box.checked = this.show.has(key));
			this.store();
			this.change();
		};

		const panel = E('div', { 'class': 'tp-panel' }, [
			choice([ [ _('Topology'), '' ], [ _('Infrastructure'), '' ] ], this.infra, (infra) => {
				this.infra = infra;
				this.data = null;
				this.mode();
				this.change();
			}),
			option('traffic', _('Show internet traffic'), 'tp-switch'),
			group(_('Device status'), [ option('offline', _('Offline'), '', this.offline), option('idle', _('Unused ports')) ], 'tp-clients'),
			group(_('Labels'), [
				option('ssid', _('SSID')), option('signal', _('Signal'), 'tp-clients'), option('channel', _('Channel')),
				option('wifi', _('Wi-Fi rate'), 'tp-clients'), option('wired', _('Wired speed'), 'tp-clients')
			]),
			group(_('Networks'), [
				option('vpn', _('VPN and containers')),
				option('provider', _('Provider name'), '', '', _('Asks Cloudflare and Team Cymru over DNS which network your public address belongs to'))
			]),
			group(_('Ports'), [ this.ports ], 'tp-infra-only'),
			group(_('Link changes'), [ this.events ], 'tp-infra-only'),
			E('div', { 'class': 'tp-row' }, [
				E('span', {}, _('Navigation')),
				choice([ [ '✋', _('Drag moves the picture') ], [ '➤', _('Pointer: select without moving') ] ], this.pointer, (pointer) => this.pointer = pointer)
			]),
			E('a', { 'href': '#', 'click': (ev) => { ev.preventDefault(); clear(); } }, _('Clear filters')),
			this.status
		]);

		this.layout = E('div', { 'class': 'tp-layout' }, [
			panel,
			E('div', { 'class': 'tp-frame' }, [
				this.viewport,
				this.card,
				E('div', { 'class': 'tp-tools' }, [
					button('⇤', _('Hide or show the filters'), () => {
						this.collapsed = !this.collapsed;
						this.store();
						this.mode();
					}),
					button('⟳', _('Refresh'), () => this.refresh()),
					button('◎', _('Centre'), () => this.center()),
					button('⤢', _('Fit to window'), () => this.fit(0.1)),
					button('+', _('Zoom in'), () => this.zoom(1.25)),
					button('−', _('Zoom out'), () => this.zoom(0.8))
				])
			])
		]);

		this.bind();
		let width = 0;
		new ResizeObserver(() => {
			if (width && width != this.viewport.clientWidth)
				this.fit(0.6);
			width = this.viewport.clientWidth;
		}).observe(this.viewport);
		this.mode();
		document.addEventListener('visibilitychange', () => {
			clearTimeout(this.timer);
			if (!document.hidden)
				this.refresh();
		});
		requestAnimationFrame(() => this.refresh());
		return E('div', {}, [
			E('link', { 'rel': 'stylesheet', 'href': L.resource('topologifi/topologifi.css') }),
			E('h2', {}, _('Topology')),
			this.layout
		]);
	},

	mode() {
		this.layout.classList.toggle('tp-infra', this.infra);
		this.layout.classList.toggle('tp-collapsed', this.collapsed);
	},

	store() {
		try {
			localStorage.setItem(KEY, JSON.stringify({ show: [ ...this.show ], fold: [ ...this.fold ],
				infra: this.infra, pointer: this.pointer, collapsed: this.collapsed }));
		} catch (e) {}
	},

	/* light text means a dark theme; checked each time, themes switch live */
	backdrop() {
		this.probe = this.probe || document.createElement('canvas').getContext('2d', { willReadFrequently: true });
		this.probe.fillStyle = getComputedStyle(this.layout).color;
		this.probe.fillRect(0, 0, 1, 1);
		const [ r, g, b ] = this.probe.getImageData(0, 0, 1, 1).data;
		this.layout.classList.toggle('tp-dark', r * 299 + g * 587 + b * 114 > 128000);
	},

	/* what to ask for, which is also the name of the answer */
	wanted() {
		const show = [ ...this.show, ...(this.infra ? [ 'infra' ] : []) ];
		return [ [ ...this.fold ].sort().join(','), show.sort().join(',') ];
	},

	/* a choice seen before is drawn at once, the fresh one follows */
	change() {
		const known = this.seen.get(String(this.wanted()));
		if (known)
			this.paint(known);
		this.refresh();
	},

	paint(r) {
		this.update(r);
		this.status.textContent = _('%d online').format(r.online);
		this.offline.textContent = '(%d)'.format(r.offline);
		if (!this.infra)
			return;
		if (r.panel)
			this.ports.innerHTML = r.panel;
		else
			this.ports.textContent = _('no hardware ports');
		this.events.replaceChildren(...(r.events?.length ? r.events : [ _('none in the system log') ]).map((e) => text('div', e)));
	},

	refresh() {
		clearTimeout(this.timer);
		this.backdrop();
		if (this.busy) {
			this.again = true;
			return;
		}
		this.busy = true;
		const wanted = this.wanted(), key = String(wanted);
		let wait = INTERVAL;
		callRender(...wanted).then((r) => {
			if (!r || !r.svg)
				throw new Error(r && r.error || _('empty answer'));
			if (this.seen.size > 15)
				this.seen.clear();
			this.seen.set(key, r);
			if (/class="tp-link"[^>]*>measuring…</.test(r.svg))
				wait = SOON;
			/* the choice has changed meanwhile: this answer is already old */
			if (key == String(this.wanted()))
				this.paint(r);
		}).catch((e) => {
			this.status.textContent = _('Cannot read the topology: %s').format(e.message);
		}).then(() => {
			this.busy = false;
			if (this.again) {
				this.again = false;
				this.refresh();
			}
			else if (!document.hidden) {
				this.timer = setTimeout(() => this.refresh(), wait);
			}
		});
	},

	update(r) {
		const old = this.data;
		this.data = r;
		if (old && old.svg === r.svg)
			return;
		/* keep the router where it is when the tree grows or shrinks */
		if (old) {
			this.x += (old.anchor_x - r.anchor_x) * this.k;
			this.y += (old.anchor_y - r.anchor_y) * this.k;
		}
		this.canvas.innerHTML = r.svg;
		/* the new dashes carry on where the old ones were */
		this.canvas.firstElementChild.setCurrentTime(performance.now() / 1000);
		old ? this.apply() : this.fit(0.6);
	},

	/* details of a node; for a device also its name and picture */
	details(node) {
		this.card.hidden = !node;
		if (!node)
			return;
		const tip = node.querySelector('title')?.textContent;
		const lines = tip ? tip.split('\n') : [ ...node.querySelectorAll('text') ].map((t) => t.textContent);
		const close = E('button', { 'type': 'button', 'class': 'btn cbi-button tp-close', 'click': () => this.details(null) }, '×');
		this.card.replaceChildren(close, ...lines.filter((l) => l).map((l, i) => text('div', l, i ? '' : 'tp-title')));

		const id = node.getAttribute('data-id');
		if (!id.startsWith('c-'))
			return;
		const name = E('input', { 'type': 'text', 'maxlength': 40, 'placeholder': _('Automatic name') });
		name.value = node.getAttribute('data-name') || '';
		const kind = E('select', {}, [ E('option', { 'value': '' }, _('Automatic picture')), ...KINDS.map((k) => E('option', { 'value': k }, k)) ]);
		kind.value = node.getAttribute('data-kind') || '';
		const save = () => callAlias(id.slice(2), name.value, kind.value).then((r) => {
			if (r?.error)
				throw new Error(r.error);
			this.details(null);
			/* the old answers still carry the old name */
			this.seen.clear();
			this.refresh();
		}).catch((e) => this.card.append(text('div', _('Not saved: %s').format(e.message))));
		this.card.append(name, kind, E('button', { 'type': 'button', 'class': 'btn cbi-button cbi-button-save', 'click': save }, _('Save')));
	},

	apply() {
		this.canvas.style.transform = `translate(${this.x}px, ${this.y}px) scale(${this.k})`;
	},

	center() {
		if (!this.data)
			return;
		this.x = this.viewport.clientWidth / 2 - this.data.anchor_x * this.k;
		this.y = this.viewport.clientHeight / 2 - this.data.anchor_y * this.k;
		this.apply();
	},

	/* the whole tree, but not smaller than `min`; if it then does not fit, it
	   starts at the left edge with the router half way down */
	fit(min) {
		if (!this.data)
			return;
		const w = this.viewport.clientWidth, h = this.viewport.clientHeight;
		const exact = Math.min(w / this.data.width, h / this.data.height, 1);
		this.k = Math.max(exact, min);
		const width = this.data.width * this.k, height = this.data.height * this.k;
		this.x = Math.max(0, (w - width) / 2);
		this.y = height > h ? clamp(h / 2 - this.data.anchor_y * this.k, h - height, 0) : (h - height) / 2;
		this.apply();
	},

	zoom(factor, cx, cy) {
		cx = cx ?? this.viewport.clientWidth / 2;
		cy = cy ?? this.viewport.clientHeight / 2;
		const k = clamp(this.k * factor, 0.1, 3);
		this.x = cx - (cx - this.x) * k / this.k;
		this.y = cy - (cy - this.y) * k / this.k;
		this.k = k;
		this.apply();
	},

	bind() {
		const el = this.viewport, pointers = new Map();
		let travel = 0, fingers = 0;
		const local = (ev) => {
			const box = el.getBoundingClientRect();
			return [ ev.clientX - box.left, ev.clientY - box.top ];
		};

		el.addEventListener('wheel', (ev) => {
			ev.preventDefault();
			const delta = ev.deltaY * (ev.deltaMode == 1 ? 16 : 1);
			this.zoom(Math.exp(-delta * (ev.ctrlKey ? 0.01 : 0.0015)), ...local(ev));
		}, { passive: false });

		el.addEventListener('pointerdown', (ev) => {
			if (ev.button)
				return;
			if (!pointers.size)
				travel = fingers = 0;
			pointers.set(ev.pointerId, local(ev));
			fingers = Math.max(fingers, pointers.size);
			el.setPointerCapture(ev.pointerId);
		});

		el.addEventListener('pointermove', (ev) => {
			const from = pointers.get(ev.pointerId);
			if (!from)
				return;
			const to = local(ev);
			const other = [ ...pointers ].find(([ id ]) => id != ev.pointerId)?.[1];
			travel += Math.abs(to[0] - from[0]) + Math.abs(to[1] - from[1]);
			pointers.set(ev.pointerId, to);
			/* a layer of its own while it moves, so the animation does not stall */
			el.classList.toggle('tp-dragging', travel > 5);
			if (other) {
				/* pinch: half of this finger's move pans, the distance change zooms */
				const was = Math.hypot(from[0] - other[0], from[1] - other[1]);
				const now = Math.hypot(to[0] - other[0], to[1] - other[1]);
				this.x += (to[0] - from[0]) / 2;
				this.y += (to[1] - from[1]) / 2;
				if (was)
					this.zoom(now / was, (to[0] + other[0]) / 2, (to[1] + other[1]) / 2);
			}
			else if (!this.pointer) {
				this.x += to[0] - from[0];
				this.y += to[1] - from[1];
				this.apply();
			}
		});

		const release = (ev) => {
			const held = pointers.delete(ev.pointerId);
			if (!pointers.size)
				el.classList.remove('tp-dragging');
			if (!held || ev.type != 'pointerup' || fingers > 1 || travel > 5)
				return;
			/* a click, not a drag: the capture hides the real target */
			const target = document.elementFromPoint(ev.clientX, ev.clientY);
			const id = target?.closest('[data-fold]')?.getAttribute('data-fold');
			if (!id)
				return this.details(target?.closest('[data-id]'));
			this.fold.has(id) ? this.fold.delete(id) : this.fold.add(id);
			this.store();
			this.change();
		};
		el.addEventListener('pointerup', release);
		el.addEventListener('pointercancel', release);
		/* the button was let go somewhere that sent no pointerup */
		el.addEventListener('lostpointercapture', release);
	}
});
