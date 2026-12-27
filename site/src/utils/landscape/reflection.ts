interface Sighting {
  time: number;
  position: number;
}

/** Remembers where the boat was, to show its reflection late. */
export class DelayedReflection {
  private sightings: Sighting[] = [];

  record(time: number, position: number) {
    this.sightings.push({ time, position });
  }

  /** The position `delay` milliseconds before `time`. Older ones are forgotten. */
  positionAt(time: number, delay: number) {
    const recent = this.sightings.findIndex(sighting => sighting.time > time - delay);
    const index = recent === -1 ? this.sightings.length - 1 : Math.max(0, recent - 1);
    this.sightings = this.sightings.slice(index);
    return this.sightings[0].position;
  }
}
