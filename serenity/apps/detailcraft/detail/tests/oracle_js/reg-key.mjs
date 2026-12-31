// node --import ./reg-key.mjs <script>: registers hook-key.mjs.
import { register } from 'node:module';
register('./hook-key.mjs', import.meta.url);
