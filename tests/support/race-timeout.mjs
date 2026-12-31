// Keep the deadline active while waiting, but never retain it after settlement.
export async function raceWithTimeout(operation, ms, onTimeout) {
  let timer;
  try {
    return await Promise.race([operation, new Promise((resolve, reject) => {
      timer = setTimeout(() => {
        try { resolve(onTimeout()); } catch (error) { reject(error); }
      }, ms);
    })]);
  } finally { clearTimeout(timer); }
}
