import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;

@RestController
@RequestMapping(path = "/api", value = "/api")
final class OrdersController {
    @GetMapping(path = {"/orders/{id}", "/orders/42"})
    public String read(@PathVariable int id) {
        return Integer.toString(id);
    }

    @GetMapping(path = {"/orders/special", "/catalog/special"})
    public String read(String label) {
        return "special";
    }

    @GetMapping
    public String root() {
        return "root";
    }
}
