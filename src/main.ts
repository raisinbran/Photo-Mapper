import { mount } from 'svelte';
import App from './App.svelte';
import { installDropdowns } from './lib/dropdown';
import { installScrollBars } from './lib/scrollBars';
import './lib/tokens.css';
import './lib/shared.css';
import './lib/publish.css';
import './lib/controls.css';

installDropdowns();
installScrollBars();
mount(App, { target: document.getElementById('app')! });
