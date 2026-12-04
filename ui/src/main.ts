import { mount } from 'svelte'
import '@fontsource/cinzel/600.css'
import '@fontsource/cinzel/700.css'
import './theme.css'
import App from './App.svelte'

const target = document.getElementById('app')
if (!target) throw new Error('#app missing from index.html')

export default mount(App, { target })
