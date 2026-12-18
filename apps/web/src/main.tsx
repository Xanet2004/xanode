import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import App from './App';
import { locale } from './messages';
import './styles.css';

document.documentElement.lang = locale;
const root = document.getElementById('root');
if (!root) throw new Error('Application root is missing');
createRoot(root).render(<StrictMode><App /></StrictMode>);
