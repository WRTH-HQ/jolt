package main

import (
	"fmt"
	"math"
	"time"
)

type Particles struct {
	x, y, z    []float32
	vx, vy, vz []float32
	mass       []float32
	life       []int32
}

func (p *Particles) push(id int) {
	p.x = append(p.x, float32((id*37)%1000)*0.01)
	p.y = append(p.y, float32(((id*53)%1000)+100)*0.01)
	p.z = append(p.z, float32((id*71)%1000)*0.01)
	p.vx = append(p.vx, float32(int32((id*19)%200)-100)*0.005)
	p.vy = append(p.vy, float32(int32((id*29)%200)-50)*0.005)
	p.vz = append(p.vz, float32(int32((id*41)%200)-100)*0.005)
	p.mass = append(p.mass, float32(1+(id%10)))
	p.life = append(p.life, int32(2+(id%6)))
}

func (p *Particles) swapRemove(idx int) {
	last := len(p.x) - 1
	if idx != last {
		p.x[idx] = p.x[last]
		p.y[idx] = p.y[last]
		p.z[idx] = p.z[last]
		p.vx[idx] = p.vx[last]
		p.vy[idx] = p.vy[last]
		p.vz[idx] = p.vz[last]
		p.mass[idx] = p.mass[last]
		p.life[idx] = p.life[last]
	}
	p.x = p.x[:last]
	p.y = p.y[:last]
	p.z = p.z[:last]
	p.vx = p.vx[:last]
	p.vy = p.vy[:last]
	p.vz = p.vz[:last]
	p.mass = p.mass[:last]
	p.life = p.life[:last]
}

func (p *Particles) stepColumns() {
	const dt float32 = 0.016
	const gdt float32 = -9.81 * 0.016
	const drag float32 = 0.999
	const bounce float32 = -0.85

	xs, vx := p.x, p.vx
	for i := range xs {
		v := vx[i] * drag
		vx[i] = v
		xs[i] += v * dt
	}

	ys, vy := p.y, p.vy
	for i := range ys {
		v := (vy[i] + gdt) * drag
		pos := ys[i] + v*dt
		if pos < 0 {
			pos = -pos
			v *= bounce
		}
		vy[i] = v
		ys[i] = pos
	}

	zs, vz := p.z, p.vz
	for i := range zs {
		v := vz[i] * drag
		vz[i] = v
		zs[i] += v * dt
	}
}

func benchSoaSim() {
	const count = 250000
	const ticks = 120
	const totalOps = count * ticks

	t0 := time.Now()
	var p Particles
	for i := 0; i < count; i++ {
		p.push(i)
	}

	nextID := count
	var respawned int64
	for t := 0; t < ticks; t++ {
		p.stepColumns()

		if (t+1)%20 == 0 {
			life := p.life
			for i := range life {
				life[i]--
			}

			i := 0
			expired := 0
			for i < len(p.life) {
				if p.life[i] <= 0 {
					p.swapRemove(i)
					expired++
				} else {
					i++
				}
			}

			for r := 0; r < expired; r++ {
				p.push(nextID)
				nextID++
			}
			respawned += int64(expired)
		}
	}

	var posSum float64
	var lifeSum int64
	for i := range p.x {
		posSum += float64(p.x[i]) + float64(p.y[i]) + float64(p.z[i])
		lifeSum += int64(p.life[i])
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6

	posInt := int64(math.Round(posSum))
	errors := 0
	if len(p.x) != count || respawned != 251158 || lifeSum != 755207 {
		errors = 1
	}
	opsSec := 0.0
	if elapsedMs > 0 {
		opsSec = float64(totalOps) * 1000.0 / elapsedMs
	}
	fmt.Printf(`{"bench":"soa_sim","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"respawned":%d,"life_sum":%d,"pos_sum":%d}`+"\n",
		totalOps, errors, elapsedMs, opsSec, respawned, lifeSum, posInt)
}

func main() {
	benchSoaSim()
}
