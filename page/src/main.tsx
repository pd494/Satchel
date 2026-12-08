import { QueryClientProvider } from "@tanstack/react-query"
import { createRoot } from "react-dom/client"
import { Toaster } from "sonner"

import "./index.css"
import { App } from "@/components/App/App"
import { Queries } from "@/model/queries"

const root = document.getElementById("root")
if (!root) throw new Error("index.html has no #root element.")

createRoot(root).render(
  <QueryClientProvider client={Queries.client}>
    <div vaul-drawer-wrapper="" className="h-full bg-white">
      <App />
    </div>
    <Toaster
      position="bottom-center"
      toastOptions={{
        unstyled: true,
        className:
          "rounded-[20px] bg-[rgba(30,30,30,.86)] px-4 py-2.5 text-[13.5px] font-medium text-white backdrop-blur-[20px]",
      }}
    />
  </QueryClientProvider>,
)
