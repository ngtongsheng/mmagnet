import { useQueue } from "./use-queue.ts";

export default function App() {
  const { queue, error } = useQueue();
  return (
    <main>
      <h1>Magnet</h1>
      {error && <p role="alert">{error}</p>}
      <ul>
        {queue?.jobs.map((job) => (
          <li key={job.id}>
            {job.name ?? job.infoHash}: {job.paused ? "paused" : job.state}
          </li>
        ))}
      </ul>
    </main>
  );
}
