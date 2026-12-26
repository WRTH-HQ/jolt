package main

import (
	"encoding/json"
	"fmt"
	"math"
	"strconv"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func benchMap() {
	keys := make([]string, 10000)
	for i := 0; i < 10000; i++ {
		keys[i] = "key-" + strconv.Itoa(i)
	}
	errors := 0
	t0 := time.Now()
	for r := 0; r < 2; r++ {
		m := make(map[string]int64)
		for i := 0; i < 10000; i++ {
			m[keys[i]] = int64(i*3 + 1)
		}
		var sum int64
		for pass := 0; pass < 4; pass++ {
			for i := 0; i < 10000; i++ {
				if v, ok := m[keys[i]]; ok {
					sum += v
				}
			}
		}
		if sum != 599980000 {
			errors++
		}
		for i := 9999; i >= 9750; i-- {
			if _, ok := m[keys[i]]; !ok {
				errors++
			}
			delete(m, keys[i])
		}
		for i := 0; i < 5000; i += 20 {
			if _, ok := m[keys[i]]; !ok {
				errors++
			}
			delete(m, keys[i])
		}
		if len(m) != 9500 {
			errors++
		}
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	b, _ := json.Marshal(map[string]any{
		"bench": "map", "ops": 101000, "errors": errors,
		"elapsed_ms": round2(elapsedMs), "ops_per_sec": round2(101000.0 * 1000.0 / elapsedMs),
	})
	fmt.Println(string(b))
}


func main() {
	benchMap()
}
