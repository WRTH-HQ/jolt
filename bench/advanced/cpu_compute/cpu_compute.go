package main

import (
	"fmt"
	"math"
	"time"
)

func benchCpuCompute() {
	t0 := time.Now()
	const n = 512
	a := make([]float64, n*n)
	b := make([]float64, n*n)
	c := make([]float64, n*n)
	for i := 0; i < n; i++ {
		for j := 0; j < n; j++ {
			a[i*n+j] = float64((i*7+j*13)%100) * 0.01
			b[i*n+j] = float64((i*11+j*5)%100) * 0.01
		}
	}
	for i := 0; i < n; i++ {
		rowC := i * n
		rowA := i * n
		for k := 0; k < n; k++ {
			aik := a[rowA+k]
			rowB := k * n
			for j := 0; j < n; j++ {
				c[rowC+j] += aik * b[rowB+j]
			}
		}
	}
	matSum := 0.0
	for _, v := range c {
		matSum += v
	}

	const limit = 20000000
	isComp := make([]uint8, limit+1)
	for p := 2; p*p <= limit; p++ {
		if isComp[p] == 0 {
			for m := p * p; m <= limit; m += p {
				isComp[m] = 1
			}
		}
	}
	primes := 0
	for i := 2; i <= limit; i++ {
		if isComp[i] == 0 {
			primes++
		}
	}

	const solarMass = 4.0 * math.Pi * math.Pi
	const daysPerYear = 365.24
	bx := [5]float64{0, 4.8414314424647209, 8.34336671824457987, 12.894369562139131, 15.3796971148509165}
	by := [5]float64{0, -1.16032004402742839, 4.12479856412430479, -15.1111514016986312, -25.9193146099879641}
	bz := [5]float64{0, -0.103622044471123109, -0.403523417114321381, -0.223307578892655734, 0.179258772950371181}
	vx := [5]float64{0, 1.66007664274403694e-3 * daysPerYear, -2.76742510726862411e-3 * daysPerYear, 2.96460137564761618e-3 * daysPerYear, 2.68067772490389322e-3 * daysPerYear}
	vy := [5]float64{0, 7.69901118419740425e-3 * daysPerYear, 4.99852801234917238e-3 * daysPerYear, 2.37847173959480950e-3 * daysPerYear, 1.62824170038242295e-3 * daysPerYear}
	vz := [5]float64{0, -6.90460016972063023e-5 * daysPerYear, 2.30417297573763929e-5 * daysPerYear, -2.96589568540237556e-5 * daysPerYear, -9.51592254519715870e-5 * daysPerYear}
	mass := [5]float64{solarMass, 9.54791938424326609e-4 * solarMass, 2.85885980666130812e-4 * solarMass, 4.36624404335156298e-5 * solarMass, 5.15138902046611451e-5 * solarMass}
	px, py, pz := 0.0, 0.0, 0.0
	for i := 0; i < 5; i++ {
		px += vx[i] * mass[i]
		py += vy[i] * mass[i]
		pz += vz[i] * mass[i]
	}
	vx[0], vy[0], vz[0] = -px/solarMass, -py/solarMass, -pz/solarMass
	const dt = 0.01
	for step := 0; step < 5000000; step++ {
		for i := 0; i < 5; i++ {
			for j := i + 1; j < 5; j++ {
				dx, dy, dz := bx[i]-bx[j], by[i]-by[j], bz[i]-bz[j]
				d2 := dx*dx + dy*dy + dz*dz
				mag := dt / (d2 * math.Sqrt(d2))
				mj, mi := mass[j]*mag, mass[i]*mag
				vx[i] -= dx * mj
				vy[i] -= dy * mj
				vz[i] -= dz * mj
				vx[j] += dx * mi
				vy[j] += dy * mi
				vz[j] += dz * mi
			}
		}
		for i := 0; i < 5; i++ {
			bx[i] += dt * vx[i]
			by[i] += dt * vy[i]
			bz[i] += dt * vz[i]
		}
	}
	energy := 0.0
	for i := 0; i < 5; i++ {
		energy += 0.5 * mass[i] * (vx[i]*vx[i] + vy[i]*vy[i] + vz[i]*vz[i])
		for j := i + 1; j < 5; j++ {
			dx, dy, dz := bx[i]-bx[j], by[i]-by[j], bz[i]-bz[j]
			energy -= (mass[i] * mass[j]) / math.Sqrt(dx*dx+dy*dy+dz*dz)
		}
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	const ops = 512*512*512 + 20000000 + 5000000
	matInt := int(math.Round(matSum))
	engInt := int(math.Round(energy * 10000))
	errors := 0
	if primes != 1270607 || matInt != 32882094 || engInt != -1691 {
		errors = 1
	}
	fmt.Printf(`{"bench":"cpu_compute","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"primes":%d,"mat_sum":%d,"energy_x10k":%d}`+"\n",
		ops, errors, elapsedMs, float64(ops)*1000.0/elapsedMs, primes, matInt, engInt)
}


func main() {
	benchCpuCompute()
}
