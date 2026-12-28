import type { APIRoute } from 'astro';
import data from '../../data/terminal-comparison.json' with { type: 'json' };

// Every sample behind the performance page's comparison.
export const GET: APIRoute = () => new Response(JSON.stringify(data), { headers: { 'Content-Type': 'application/json' } });
