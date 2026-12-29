// node --import ./reg.mjs <script>: registers the hook of this folder.
import { register } from 'node:module';
register('./hook.mjs', import.meta.url);
