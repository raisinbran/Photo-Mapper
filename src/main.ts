import { mount } from 'svelte';
import App from './App.svelte';
import './lib/tokens.css';
import './lib/shared.css';
import './lib/publish.css';

mount(App, { target: document.getElementById('app')! });
