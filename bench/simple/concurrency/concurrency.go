package main

import (
	"encoding/json"
	"fmt"
	"math"
	"sync"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func benchConcurrency() {
	ch := make(chan int64, 64)
	t0 := time.Now()
	var wg sync.WaitGroup
	starts := []int64{1, 10001, 20001, 30001}
	for _, st := range starts {
		wg.Add(1)
		go func(start int64) {
			defer wg.Done()
			for i := int64(0); i < 10000; i++ {
				ch <- start + i
			}
		}(st)
	}
	var sum int64
	count := 0
	for count < 40000 {
		sum += <-ch
		count++
	}
	wg.Wait()
	close(ch)
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	errors := 0
	if count != 40000 || sum != 800020000 {
		errors = 1
	}
	b, _ := json.Marshal(map[string]any{
		"bench": "concurrency", "ops": 40000, "errors": errors,
		"elapsed_ms": round2(elapsedMs), "ops_per_sec": round2(40000.0 * 1000.0 / elapsedMs),
	})
	fmt.Println(string(b))
}


func main() {
	benchConcurrency()
}
